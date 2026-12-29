//! 「調整さん」風の日程調整コマンド。
//!
//! 日程調整は数日にわたって回答を集めるため、プロセスの再起動（= Railway の再デプロイ）を
//! またいで動く必要がある。そこで状態はメモリに持たず、投稿したメッセージ自体を正とする。
//! 操作のたびに埋め込みを [`Poll`] へ読み戻し、更新して描画し直す。
//! ボタンも `custom_id` だけで処理を決められるので、コレクターの待ち受けは要らない。

use std::sync::LazyLock;
use std::time::Duration;

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Utc};
use poise::serenity_prelude::{self as serenity, UserId};
use tokio::sync::Mutex;
use tracing::error;
use unicode_normalization::UnicodeNormalization;

use crate::{chosei::store::Draft, Data};

type Error = Box<dyn std::error::Error + Send + Sync>;
type ApplicationContext<'a> = poise::ApplicationContext<'a, Data, Error>;

/// 投稿済みのメッセージのボタンに入っているので、コマンド名に合わせて変えない
const ID_PREFIX: &str = "chosei";
const TITLE_PREFIX: &str = "📅 ";
const NUMBERS: [&str; 10] = ["1️⃣", "2️⃣", "3️⃣", "4️⃣", "5️⃣", "6️⃣", "7️⃣", "8️⃣", "9️⃣", "🔟"];
const MAX_CANDIDATES: usize = NUMBERS.len();
const MAX_TITLE_CHARS: usize = 80;
const MAX_LABEL_CHARS: usize = 50;
/// 埋め込みの説明文（4096文字）に必ず収まる人数
const MAX_RESPONDENTS: usize = 50;
const PREFILLED_DAYS: i64 = 7;
const MAX_START_DAYS: i64 = 365 * 2;
const MAX_AUTOCOMPLETE_CHOICES: usize = 25;
/// コマンドのインタラクショントークンは15分で失効するため、それより短くする
const MODAL_TIMEOUT: Duration = Duration::from_secs(14 * 60);
const MARKDOWN_CHARS: [char; 10] = ['\\', '*', '_', '~', '`', '|', '<', '>', '[', ']'];

/// 読み込み→更新→書き込みを直列化するロック。メッセージIDで振り分ける。
static UPDATE_LOCKS: LazyLock<[Mutex<()>; 16]> = LazyLock::new(Default::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Yes,
    Maybe,
    No,
}

impl Mark {
    fn symbol(self) -> char {
        match self {
            Self::Yes => '⭕',
            Self::Maybe => '🔺',
            Self::No => '❌',
        }
    }

    fn from_symbol(symbol: char) -> Option<Self> {
        [Self::Yes, Self::Maybe, Self::No]
            .into_iter()
            .find(|mark| mark.symbol() == symbol)
    }
}

/// 回答パネルでの操作
#[derive(Clone, Debug, PartialEq, Eq)]
enum AnswerChange {
    /// 選んだ候補を `mark` にする。以前 `mark` だった候補が外されていれば ❌ に戻す
    Select {
        mark: Mark,
        selected: Vec<usize>,
    },
    All(Mark),
    Withdraw,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Poll {
    title: String,
    owner: UserId,
    closed: bool,
    candidates: Vec<String>,
    answers: Vec<(UserId, Vec<Mark>)>,
}

#[derive(Debug)]
enum PollError {
    Closed,
    Full,
    Forbidden,
    Unreadable,
    Discord(serenity::Error),
}

impl From<serenity::Error> for PollError {
    fn from(error: serenity::Error) -> Self {
        Self::Discord(error)
    }
}

impl PollError {
    fn message(&self) -> &'static str {
        match self {
            Self::Closed => "この日程調整は締め切られています。",
            Self::Full => "回答できる人数の上限（50人）に達しています。",
            Self::Forbidden => {
                "締め切り、再開、削除は、作成者かメッセージ管理権限のある人だけができます。"
            }
            Self::Unreadable => "日程調整の内容を読み取れませんでした。",
            Self::Discord(_) => {
                "日程調整を更新できませんでした。投稿が削除されたか、Botにこのチャンネルを見る権限がない可能性があります。"
            }
        }
    }
}

impl Poll {
    fn answer_of(&self, user: UserId) -> Option<&[Mark]> {
        self.answers
            .iter()
            .find(|(id, _)| *id == user)
            .map(|(_, marks)| marks.as_slice())
    }

    fn apply(&mut self, user: UserId, change: AnswerChange) -> Result<(), PollError> {
        if self.closed {
            return Err(PollError::Closed);
        }
        if change == AnswerChange::Withdraw {
            self.answers.retain(|(id, _)| *id != user);
            return Ok(());
        }

        let index = match self.answers.iter().position(|(id, _)| *id == user) {
            Some(index) => index,
            None if self.answers.len() >= MAX_RESPONDENTS => return Err(PollError::Full),
            None => {
                self.answers
                    .push((user, vec![Mark::No; self.candidates.len()]));
                self.answers.len() - 1
            }
        };
        let marks = &mut self.answers[index].1;

        match change {
            AnswerChange::Select { mark, selected } => {
                for (index, current) in marks.iter_mut().enumerate() {
                    if selected.contains(&index) {
                        *current = mark;
                    } else if *current == mark {
                        *current = Mark::No;
                    }
                }
            }
            AnswerChange::All(mark) => marks.fill(mark),
            AnswerChange::Withdraw => {}
        }
        Ok(())
    }

    /// 候補ごとの (⭕, 🔺, ❌) の数
    fn tallies(&self) -> Vec<(usize, usize, usize)> {
        (0..self.candidates.len())
            .map(|index| {
                let count = |mark| {
                    self.answers
                        .iter()
                        .filter(|(_, marks)| marks[index] == mark)
                        .count()
                };
                (count(Mark::Yes), count(Mark::Maybe), count(Mark::No))
            })
            .collect()
    }

    fn description(&self) -> String {
        let tallies = self.tallies();
        // ⭕が多い順、同数なら🔺が多い順で最有力を決める
        let best = tallies
            .iter()
            .map(|(yes, maybe, _)| (*yes, *maybe))
            .max()
            .filter(|best| *best != (0, 0));

        let mut lines = self
            .candidates
            .iter()
            .zip(&tallies)
            .zip(NUMBERS)
            .map(|((label, (yes, maybe, no)), number)| {
                let crown = if best == Some((*yes, *maybe)) {
                    " 👑"
                } else {
                    ""
                };
                format!(
                    "{number} **{}**　⭕{yes} 🔺{maybe} ❌{no}{crown}",
                    escape_markdown(label)
                )
            })
            .collect::<Vec<_>>();

        lines.push(String::new());
        if self.answers.is_empty() {
            lines.push("まだ回答はありません。".to_string());
        } else {
            lines.push(format!("**回答 {}人**", self.answers.len()));
            lines.push(NUMBERS[..self.candidates.len()].concat());
            lines.extend(self.answers.iter().map(|(user, marks)| {
                let marks = marks.iter().map(|mark| mark.symbol()).collect::<String>();
                format!("{marks} <@{user}>")
            }));
        }
        lines.join("\n")
    }

    fn embed(&self) -> serenity::CreateEmbed {
        let (color, footer) = if self.closed {
            (0x808080, "🔒 締め切りました")
        } else {
            (0x57F287, "⭕ 行ける / 🔺 微妙 / ❌ 行けない")
        };
        serenity::CreateEmbed::new()
            .title(format!("{TITLE_PREFIX}{}", escape_markdown(&self.title)))
            .description(self.description())
            .color(color)
            .footer(serenity::CreateEmbedFooter::new(footer))
    }

    fn components(&self) -> Vec<serenity::CreateActionRow> {
        let owner = self.owner;
        let mut buttons = if self.closed {
            vec![
                serenity::CreateButton::new(format!("{ID_PREFIX}:reopen:{owner}"))
                    .label("再開する")
                    .style(serenity::ButtonStyle::Secondary),
            ]
        } else {
            vec![
                serenity::CreateButton::new(format!("{ID_PREFIX}:answer"))
                    .label("回答する")
                    .style(serenity::ButtonStyle::Primary),
                serenity::CreateButton::new(format!("{ID_PREFIX}:close:{owner}"))
                    .label("締め切る")
                    .style(serenity::ButtonStyle::Secondary),
            ]
        };
        buttons.push(
            serenity::CreateButton::new(format!("{ID_PREFIX}:delete:{owner}"))
                .label("削除")
                .style(serenity::ButtonStyle::Secondary),
        );
        vec![serenity::CreateActionRow::Buttons(buttons)]
    }

    /// 投稿済みメッセージの埋め込みとボタンから状態を復元する。[`Self::embed`] の逆変換。
    fn parse(embed: &serenity::Embed, rows: &[serenity::ActionRow]) -> Option<Self> {
        let title = unescape_markdown(embed.title.as_deref()?.strip_prefix(TITLE_PREFIX)?);
        let (candidate_lines, answer_lines) = embed.description.as_deref()?.split_once("\n\n")?;

        let candidates = candidate_lines
            .lines()
            .map(|line| {
                let (_, rest) = line.split_once("**")?;
                let (label, _) = rest.rsplit_once("**")?;
                Some(unescape_markdown(label))
            })
            .collect::<Option<Vec<_>>>()?;

        let answers = answer_lines
            .lines()
            .filter_map(|line| line.strip_suffix('>')?.split_once(" <@"))
            .map(|(marks, user)| {
                let marks = marks
                    .chars()
                    .map(Mark::from_symbol)
                    .collect::<Option<Vec<_>>>()?;
                let user = user.parse::<UserId>().ok()?;
                (marks.len() == candidates.len()).then_some((user, marks))
            })
            .collect::<Option<Vec<_>>>()?;

        let (closed, owner) =
            rows.iter()
                .flat_map(|row| &row.components)
                .find_map(|component| {
                    let serenity::ActionRowComponent::Button(button) = component else {
                        return None;
                    };
                    let serenity::ButtonKind::NonLink { custom_id, .. } = &button.data else {
                        return None;
                    };
                    match Action::parse(custom_id)? {
                        Action::Close(owner) => Some((false, owner)),
                        Action::Reopen(owner) => Some((true, owner)),
                        _ => None,
                    }
                })?;

        Some(Self {
            title,
            owner,
            closed,
            candidates,
            answers,
        })
    }

    fn from_message(message: &serenity::Message) -> Result<Self, PollError> {
        message
            .embeds
            .first()
            .and_then(|embed| Self::parse(embed, &message.components))
            .ok_or(PollError::Unreadable)
    }

    fn panel_content(&self, user: UserId) -> String {
        let mut lines = vec![format!("**{}** への回答", escape_markdown(&self.title))];
        match self.answer_of(user) {
            Some(marks) => lines.extend(self.candidates.iter().zip(marks).zip(NUMBERS).map(
                |((label, mark), number)| {
                    format!("{number} {} {}", mark.symbol(), escape_markdown(label))
                },
            )),
            None => lines.push("まだ回答していません。".to_string()),
        }
        lines.push(String::new());
        lines.push(
            "選ぶとすぐに反映されます。⭕にも🔺にも入れなかった候補は❌になります。".to_string(),
        );
        lines.join("\n")
    }

    /// 本人にだけ見える回答パネル。
    ///
    /// Discordクライアントは同じ `custom_id` のメニューの選択状態を保持することがあるため、
    /// 描画ごとに異なる `nonce` を付けて、常に最新の回答を初期値として表示させる。
    fn panel_components(
        &self,
        user: UserId,
        poll_id: serenity::MessageId,
        nonce: u64,
    ) -> Vec<serenity::CreateActionRow> {
        let marks = self.answer_of(user);
        let select = |action: &str, mark: Mark, placeholder: &str| {
            let options = self
                .candidates
                .iter()
                .zip(NUMBERS)
                .enumerate()
                .map(|(index, (label, number))| {
                    serenity::CreateSelectMenuOption::new(label, index.to_string())
                        .emoji(serenity::ReactionType::Unicode(number.to_string()))
                        .default_selection(marks.is_some_and(|marks| marks[index] == mark))
                })
                .collect();
            serenity::CreateActionRow::SelectMenu(
                serenity::CreateSelectMenu::new(
                    format!("{ID_PREFIX}:{action}:{poll_id}:{nonce}"),
                    serenity::CreateSelectMenuKind::String { options },
                )
                .placeholder(placeholder)
                .min_values(0)
                .max_values(self.candidates.len() as u8),
            )
        };
        let button = |action: &str, label: &str| {
            serenity::CreateButton::new(format!("{ID_PREFIX}:{action}:{poll_id}"))
                .label(label)
                .style(serenity::ButtonStyle::Secondary)
        };

        vec![
            select("yes", Mark::Yes, "⭕ 行ける候補を選ぶ"),
            select("maybe", Mark::Maybe, "🔺 微妙な候補を選ぶ"),
            serenity::CreateActionRow::Buttons(vec![
                button("allyes", "全部⭕"),
                button("allno", "全部❌"),
                button("withdraw", "回答を取り消す").disabled(marks.is_none()),
            ]),
        ]
    }
}

/// `custom_id` が表す操作
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    OpenPanel,
    Close(UserId),
    Reopen(UserId),
    /// 投稿の「削除」。確認を出すだけで、まだ消さない
    AskDelete(UserId),
    ConfirmDelete(serenity::MessageId, UserId),
    Select(Mark, serenity::MessageId),
    All(Mark, serenity::MessageId),
    Withdraw(serenity::MessageId),
}

impl Action {
    fn parse(custom_id: &str) -> Option<Self> {
        let mut parts = custom_id.split(':');
        if parts.next()? != ID_PREFIX {
            return None;
        }
        let action = parts.next()?;
        if action == "answer" {
            return Some(Self::OpenPanel);
        }

        // IDの0はserenity側でpanicするため、ここで弾く
        let mut next_id = || parts.next()?.parse::<u64>().ok().filter(|id| *id != 0);
        let id = next_id()?;
        match action {
            "close" => Some(Self::Close(UserId::new(id))),
            "reopen" => Some(Self::Reopen(UserId::new(id))),
            "delete" => Some(Self::AskDelete(UserId::new(id))),
            "confirmdelete" => Some(Self::ConfirmDelete(id.into(), UserId::new(next_id()?))),
            "yes" => Some(Self::Select(Mark::Yes, id.into())),
            "maybe" => Some(Self::Select(Mark::Maybe, id.into())),
            "allyes" => Some(Self::All(Mark::Yes, id.into())),
            "allno" => Some(Self::All(Mark::No, id.into())),
            "withdraw" => Some(Self::Withdraw(id.into())),
            _ => None,
        }
    }
}

fn escape_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if MARKDOWN_CHARS.contains(&character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn unescape_markdown(text: &str) -> String {
    let mut unescaped = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            unescaped.extend(characters.next());
        } else {
            unescaped.push(character);
        }
    }
    unescaped
}

/// 制御文字を除き、連続する空白を1つにまとめる
fn normalize_line(line: &str) -> String {
    line.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|character| !character.is_control())
        .collect()
}

fn parse_candidates(input: &str) -> Result<Vec<String>, String> {
    let mut candidates: Vec<String> = Vec::new();
    for line in input.lines() {
        let label = normalize_line(line);
        if label.is_empty() || candidates.contains(&label) {
            continue;
        }
        if label.chars().count() > MAX_LABEL_CHARS {
            return Err(format!(
                "候補は1つ{MAX_LABEL_CHARS}文字以内で入力してください。"
            ));
        }
        candidates.push(label);
    }

    if candidates.is_empty() {
        return Err("候補を1つ以上入力してください。".to_string());
    }
    if candidates.len() > MAX_CANDIDATES {
        return Err(format!(
            "候補は{MAX_CANDIDATES}個までです（入力は{}個）。",
            candidates.len()
        ));
    }
    Ok(candidates)
}

pub fn japan_today(now: DateTime<Utc>) -> NaiveDate {
    let jst = FixedOffset::east_opt(9 * 60 * 60).expect("JST is a valid offset");
    now.with_timezone(&jst).date_naive()
}

/// `1/10(土)` の形にする
fn date_label(date: NaiveDate) -> String {
    const WEEKDAYS: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
    let weekday = WEEKDAYS[date.weekday().num_days_from_sunday() as usize];
    format!("{}/{}({weekday})", date.month(), date.day())
}

/// 全角や「1月10日」形式の揺れを `1/10` に寄せ、曜日を落とす
fn normalize_date_input(input: &str) -> String {
    let input = input.nfkc().collect::<String>();
    let date = input.split('(').next().unwrap_or_default();
    date.trim()
        .trim_end_matches('日')
        .replace(['年', '月', '-'], "/")
}

/// 開始日を読み取る。年を省略したときは、今日以降で最も近い年とみなす。
/// 過去の日付と、`MAX_START_DAYS` より先の日付は受け付けない。
fn parse_start_date(input: &str, today: NaiveDate) -> Option<NaiveDate> {
    let normalized = normalize_date_input(input);
    let parts = normalized
        .split('/')
        .map(|part| part.trim().parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    let acceptable = today..=today + chrono::Duration::days(MAX_START_DAYS);

    match parts[..] {
        [year, month, day] => NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month, day)
            .filter(|date| acceptable.contains(date)),
        [month, day] => [today.year(), today.year() + 1]
            .into_iter()
            .filter_map(|year| NaiveDate::from_ymd_opt(year, month, day))
            .find(|date| acceptable.contains(date)),
        _ => None,
    }
}

/// 開始日の補完候補。未入力なら今日から順に、入力中なら前方一致する日付を並べる
fn start_date_suggestions(partial: &str, today: NaiveDate) -> Vec<NaiveDate> {
    let prefix = normalize_date_input(partial);
    let exact = parse_start_date(partial, today);
    let matching = (0..=365)
        .map(|days| today + chrono::Duration::days(days))
        .filter(|date| Some(*date) != exact && date_label(*date).starts_with(&prefix));
    exact
        .into_iter()
        .chain(matching)
        .take(MAX_AUTOCOMPLETE_CHOICES)
        .collect()
}

async fn autocomplete_start_date(
    _ctx: ApplicationContext<'_>,
    partial: &str,
) -> Vec<serenity::AutocompleteChoice> {
    start_date_suggestions(partial, japan_today(Utc::now()))
        .into_iter()
        .map(|date| {
            // 値には年も含め、年をまたぐ日付でも選んだとおりに解釈させる
            let value = format!("{}/{}/{}", date.year(), date.month(), date.day());
            serenity::AutocompleteChoice::new(date_label(date), value)
        })
        .collect()
}

/// 開始日から1週間分を、モーダルの初期値として並べる
fn default_candidates(start: NaiveDate, time: Option<&str>) -> String {
    (0..PREFILLED_DAYS)
        .map(|days| {
            let day = date_label(start + chrono::Duration::days(days));
            match time {
                Some(time) => format!("{day} {time}"),
                None => day,
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[derive(Debug, poise::Modal)]
#[name = "日程調整を作る"]
struct ChoseiModal {
    #[name = "候補（1行に1つ、10個まで）"]
    #[placeholder = "1/10(土) 21:00"]
    #[paragraph]
    #[max_length = 1000]
    candidates: String,
}

/// 入力を確かめて、まだ回答のない日程調整を作る
fn new_poll(title: &str, candidates: &str, owner: UserId) -> Result<Poll, String> {
    let title = normalize_line(title);
    if title.is_empty() {
        return Err("イベント名を入力してください。".to_string());
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!(
            "イベント名は{MAX_TITLE_CHARS}文字以内で入力してください。"
        ));
    }
    Ok(Poll {
        title,
        owner,
        closed: false,
        candidates: parse_candidates(candidates)?,
        answers: Vec::new(),
    })
}

/// 作成ページから投稿するメッセージ。
/// コマンドの返信と違って実行者が表示されないので、本文で作成者を示す（通知はしない）。
pub fn poll_message(
    title: &str,
    candidates: &str,
    owner: UserId,
) -> Result<serenity::CreateMessage, String> {
    let poll = new_poll(title, candidates, owner)?;
    Ok(serenity::CreateMessage::new()
        .content(format!("<@{owner}> さんが日程調整を作りました"))
        .allowed_mentions(serenity::CreateAllowedMentions::new())
        .embed(poll.embed())
        .components(poll.components()))
}

/// 投稿と、回答のたびに投稿を読み直して編集するのに必要な権限
fn required_permissions(in_thread: bool) -> serenity::Permissions {
    let send = if in_thread {
        serenity::Permissions::SEND_MESSAGES_IN_THREADS
    } else {
        serenity::Permissions::SEND_MESSAGES
    };
    send | serenity::Permissions::VIEW_CHANNEL
        | serenity::Permissions::READ_MESSAGE_HISTORY
        | serenity::Permissions::EMBED_LINKS
}

async fn reply_privately(
    ctx: ApplicationContext<'_>,
    content: impl Into<String>,
) -> Result<(), Error> {
    ctx.send(
        poise::CreateReply::default()
            .content(content)
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

/// 調整さんのように、候補日への⭕🔺❌を集めて集計します
#[poise::command(slash_command, guild_only, rename = "chousei")]
pub async fn chosei(
    ctx: ApplicationContext<'_>,
    #[description = "イベント名（例: 新年会）"]
    #[rename = "イベント名"]
    #[max_length = 80]
    title: Option<String>,
    #[description = "候補を選び始める日（例: 1/10、既定: 明日）"]
    #[rename = "開始日"]
    #[autocomplete = "autocomplete_start_date"]
    start_date: Option<String>,
    #[description = "候補に付ける時刻（例: 21:00〜）"]
    #[rename = "時刻"]
    #[max_length = 20]
    time: Option<String>,
) -> Result<(), Error> {
    let in_thread = ctx.interaction.channel.as_ref().is_some_and(|channel| {
        matches!(
            channel.kind,
            serenity::ChannelType::PublicThread
                | serenity::ChannelType::PrivateThread
                | serenity::ChannelType::NewsThread
        )
    });
    if ctx
        .interaction
        .app_permissions
        .is_some_and(|permissions| !permissions.contains(required_permissions(in_thread)))
    {
        return reply_privately(
            ctx,
            "このチャンネルで使うには、Botに「チャンネルを見る」「メッセージを送信」「メッセージ履歴を読む」「埋め込みリンク」の権限が必要です。",
        )
        .await;
    }

    let today = japan_today(Utc::now());
    let start = match start_date.as_deref() {
        Some(input) => parse_start_date(input, today),
        None => Some(today + chrono::Duration::days(1)),
    };
    let Some(start) = start else {
        return reply_privately(
            ctx,
            "開始日を読み取れませんでした。`1/10` や `2027/1/10` のように、今日から2年以内の日付を入力してください。",
        )
        .await;
    };
    let title = normalize_line(title.as_deref().unwrap_or_default());
    let time = normalize_line(time.as_deref().unwrap_or_default());

    match (&ctx.data.chosei_drafts, ctx.interaction.guild_id) {
        (Some(drafts), Some(guild_id)) => {
            let url = drafts.issue(Draft {
                owner_id: ctx.interaction.user.id.get(),
                guild_id: guild_id.get(),
                channel_id: ctx.interaction.channel_id.get(),
                title,
                start,
                time,
            });
            let button = serenity::CreateButton::new_link(url).label("カレンダーを開く");
            ctx.send(
                poise::CreateReply::default()
                    .content("カレンダーで候補日を選んでください。できあがった日程調整は、このチャンネルに投稿されます。\n-# リンクはあなた専用です。1時間以内に1回だけ使えます。")
                    .components(vec![serenity::CreateActionRow::Buttons(vec![button])])
                    .ephemeral(true),
            )
            .await?;
            Ok(())
        }
        _ => create_with_modal(ctx, title, start, time).await,
    }
}

/// 作成ページが使えない環境では、Discordの入力フォームで候補を受け取る
async fn create_with_modal(
    ctx: ApplicationContext<'_>,
    title: String,
    start: NaiveDate,
    time: String,
) -> Result<(), Error> {
    if title.is_empty() {
        return reply_privately(ctx, "`イベント名` を入力してください。").await;
    }
    let time = (!time.is_empty()).then_some(time.as_str());
    let defaults = ChoseiModal {
        candidates: default_candidates(start, time),
    };
    let Some(input) = poise::execute_modal(ctx, Some(defaults), Some(MODAL_TIMEOUT)).await? else {
        return Ok(());
    };

    match new_poll(&title, &input.candidates, ctx.interaction.user.id) {
        Ok(poll) => {
            ctx.send(
                poise::CreateReply::default()
                    .embed(poll.embed())
                    .components(poll.components()),
            )
            .await?;
            Ok(())
        }
        Err(reason) => {
            // 書いた内容が消えないように、コピーできる形で返す
            let entered = input.candidates.replace('`', "'");
            reply_privately(ctx, format!("{reason}\n入力した候補:\n```\n{entered}\n```")).await
        }
    }
}

async fn lock_poll(message_id: serenity::MessageId) -> tokio::sync::MutexGuard<'static, ()> {
    let slot = message_id.created_at().timestamp_millis() as usize % UPDATE_LOCKS.len();
    UPDATE_LOCKS[slot].lock().await
}

/// 最新の投稿を読み直し、変更を加えて書き戻す
async fn update_poll(
    ctx: &serenity::Context,
    channel_id: serenity::ChannelId,
    message_id: serenity::MessageId,
    change: impl FnOnce(&mut Poll) -> Result<(), PollError>,
) -> Result<Poll, PollError> {
    let _guard = lock_poll(message_id).await;

    // キャッシュやインタラクションの写しは古い可能性があるので、必ずAPIから取る
    let message = ctx.http.get_message(channel_id, message_id).await?;
    let mut poll = Poll::from_message(&message)?;
    let before = poll.clone();
    change(&mut poll)?;

    if poll != before {
        channel_id
            .edit_message(
                &ctx.http,
                message_id,
                serenity::EditMessage::new()
                    .embed(poll.embed())
                    .components(poll.components()),
            )
            .await?;
    }
    Ok(poll)
}

/// 削除の前に、本人にだけ見せる確認。
/// 埋め込みを消されるなどして内容を読めない投稿（`poll` が `None`）も、片付けられるようにする。
fn delete_confirmation(
    poll: Option<&Poll>,
    poll_id: serenity::MessageId,
    owner: UserId,
) -> serenity::CreateInteractionResponseMessage {
    let question = match poll {
        Some(poll) => {
            let answers = match poll.answers.len() {
                0 => String::new(),
                count => format!("{count}人分の回答も消えます。"),
            };
            format!(
                "**{}** を削除しますか？{answers}",
                escape_markdown(&poll.title)
            )
        }
        None => "この日程調整を削除しますか？回答があれば、一緒に消えます。".to_string(),
    };
    let button =
        serenity::CreateButton::new(format!("{ID_PREFIX}:confirmdelete:{poll_id}:{owner}"))
            .label("削除する")
            .style(serenity::ButtonStyle::Danger);
    serenity::CreateInteractionResponseMessage::new()
        .content(format!(
            "{question}元には戻せません。\n-# やめるときは、このメッセージを閉じてください。"
        ))
        .components(vec![serenity::CreateActionRow::Buttons(vec![button])])
        .ephemeral(true)
}

/// 投稿を消す。内容を読めない投稿も消せるように、作成者はボタンのIDから受け取る。
async fn delete_poll(
    ctx: &serenity::Context,
    interaction: &serenity::ComponentInteraction,
    message_id: serenity::MessageId,
    owner: UserId,
) -> Result<(), PollError> {
    if !can_manage(interaction, owner) {
        return Err(PollError::Forbidden);
    }
    let _guard = lock_poll(message_id).await;
    interaction
        .channel_id
        .delete_message(&ctx.http, message_id)
        .await?;
    Ok(())
}

fn can_manage(interaction: &serenity::ComponentInteraction, owner: UserId) -> bool {
    interaction.user.id == owner
        || interaction
            .member
            .as_ref()
            .and_then(|member| member.permissions)
            .is_some_and(|permissions| permissions.manage_messages())
}

fn ephemeral(content: impl Into<String>) -> serenity::CreateInteractionResponse {
    serenity::CreateInteractionResponse::Message(
        serenity::CreateInteractionResponseMessage::new()
            .content(content)
            .ephemeral(true),
    )
}

/// 日程調整のボタン・メニュー操作を処理する。ほかの機能のコンポーネントは無視する。
pub async fn handle_component(
    ctx: &serenity::Context,
    interaction: &serenity::ComponentInteraction,
) {
    let Some(action) = Action::parse(&interaction.data.custom_id) else {
        return;
    };
    if let Err(why) = handle_action(ctx, interaction, action).await {
        error!("Error handling chosei interaction: {:?}", why);
    }
}

async fn handle_action(
    ctx: &serenity::Context,
    interaction: &serenity::ComponentInteraction,
    action: Action,
) -> Result<(), serenity::Error> {
    let user = interaction.user.id;
    let (poll_id, change) = match action {
        Action::OpenPanel => {
            let response = match Poll::from_message(&interaction.message) {
                Ok(poll) => serenity::CreateInteractionResponse::Message(
                    serenity::CreateInteractionResponseMessage::new()
                        .content(poll.panel_content(user))
                        .components(poll.panel_components(
                            user,
                            interaction.message.id,
                            interaction.id.get(),
                        ))
                        .ephemeral(true),
                ),
                Err(why) => ephemeral(why.message()),
            };
            return interaction.create_response(ctx, response).await;
        }
        Action::Close(owner) | Action::Reopen(owner) => {
            if !can_manage(interaction, owner) {
                return interaction
                    .create_response(ctx, ephemeral(PollError::Forbidden.message()))
                    .await;
            }
            let closed = matches!(action, Action::Close(_));
            interaction.defer(ctx).await?;
            let result = update_poll(
                ctx,
                interaction.channel_id,
                interaction.message.id,
                |poll| {
                    poll.closed = closed;
                    Ok(())
                },
            )
            .await;
            return match result {
                Ok(_) => Ok(()),
                Err(why) => report_failure(ctx, interaction, why).await,
            };
        }
        Action::AskDelete(owner) => {
            let response = if can_manage(interaction, owner) {
                let poll = Poll::from_message(&interaction.message).ok();
                serenity::CreateInteractionResponse::Message(delete_confirmation(
                    poll.as_ref(),
                    interaction.message.id,
                    owner,
                ))
            } else {
                ephemeral(PollError::Forbidden.message())
            };
            return interaction.create_response(ctx, response).await;
        }
        Action::ConfirmDelete(poll_id, owner) => {
            interaction
                .create_response(ctx, serenity::CreateInteractionResponse::Acknowledge)
                .await?;
            return match delete_poll(ctx, interaction, poll_id, owner).await {
                Ok(()) => {
                    interaction
                        .edit_response(
                            ctx,
                            serenity::EditInteractionResponse::new()
                                .content("日程調整を削除しました。")
                                .components(Vec::new()),
                        )
                        .await?;
                    Ok(())
                }
                Err(why) => report_failure(ctx, interaction, why).await,
            };
        }
        Action::Select(mark, poll_id) => {
            let serenity::ComponentInteractionDataKind::StringSelect { values } =
                &interaction.data.kind
            else {
                return Ok(());
            };
            let selected = values.iter().filter_map(|value| value.parse().ok());
            (
                poll_id,
                AnswerChange::Select {
                    mark,
                    selected: selected.collect(),
                },
            )
        }
        Action::All(mark, poll_id) => (poll_id, AnswerChange::All(mark)),
        Action::Withdraw(poll_id) => (poll_id, AnswerChange::Withdraw),
    };

    // 投稿の取得と編集は3秒の応答期限を超えうるので、先に受理だけ返す
    interaction
        .create_response(ctx, serenity::CreateInteractionResponse::Acknowledge)
        .await?;
    let result = update_poll(ctx, interaction.channel_id, poll_id, |poll| {
        poll.apply(user, change)
    })
    .await;
    match result {
        Ok(poll) => {
            interaction
                .edit_response(
                    ctx,
                    serenity::EditInteractionResponse::new()
                        .content(poll.panel_content(user))
                        .components(poll.panel_components(user, poll_id, interaction.id.get())),
                )
                .await?;
            Ok(())
        }
        Err(why) => report_failure(ctx, interaction, why).await,
    }
}

async fn report_failure(
    ctx: &serenity::Context,
    interaction: &serenity::ComponentInteraction,
    why: PollError,
) -> Result<(), serenity::Error> {
    if let PollError::Discord(source) = &why {
        error!("Error updating chosei poll: {:?}", source);
    }
    interaction
        .create_followup(
            ctx,
            serenity::CreateInteractionResponseFollowup::new()
                .content(why.message())
                .ephemeral(true),
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll(candidates: &[&str]) -> Poll {
        Poll {
            title: "新年会".to_string(),
            owner: UserId::new(1),
            closed: false,
            candidates: candidates.iter().map(|label| label.to_string()).collect(),
            answers: Vec::new(),
        }
    }

    /// Discordに送るJSONを経由して読み戻す
    fn round_trip(poll: &Poll) -> Option<Poll> {
        let embed = serde_json::to_value(poll.embed()).unwrap();
        let rows = serde_json::to_value(poll.components()).unwrap();
        Poll::parse(
            &serde_json::from_value(embed).unwrap(),
            &serde_json::from_value::<Vec<serenity::ActionRow>>(rows).unwrap(),
        )
    }

    fn select(mark: Mark, selected: &[usize]) -> AnswerChange {
        AnswerChange::Select {
            mark,
            selected: selected.to_vec(),
        }
    }

    #[test]
    fn state_survives_a_round_trip_through_the_message() {
        let mut poll = poll(&["1/10(土) 21:00", "1/11(日) 21:00~23:00", "1/12(月)"]);
        assert_eq!(round_trip(&poll).as_ref(), Some(&poll));

        poll.apply(UserId::new(10), select(Mark::Yes, &[0, 2]))
            .unwrap();
        poll.apply(UserId::new(20), select(Mark::Maybe, &[1]))
            .unwrap();
        assert_eq!(round_trip(&poll).as_ref(), Some(&poll));

        poll.closed = true;
        assert_eq!(round_trip(&poll).as_ref(), Some(&poll));
    }

    #[test]
    fn markdown_in_user_input_cannot_break_the_state() {
        let mut poll = poll(&[
            "**太字**",
            "末尾が\\",
            "⭕🔺 <@99>",
            "~~`a`~~ ||b|| [c](d)",
            "*",
        ]);
        poll.title = "📅 **<@1>** \\".to_string();
        poll.apply(UserId::new(10), AnswerChange::All(Mark::Yes))
            .unwrap();
        assert_eq!(round_trip(&poll).as_ref(), Some(&poll));
    }

    #[test]
    fn selecting_moves_marks_and_unselected_become_no() {
        let user = UserId::new(10);
        let mut poll = poll(&["a", "b", "c"]);

        poll.apply(user, select(Mark::Yes, &[0, 1])).unwrap();
        assert_eq!(
            poll.answer_of(user).unwrap(),
            [Mark::Yes, Mark::Yes, Mark::No]
        );

        // ⭕だった候補を🔺で選ぶと移動し、触れていない⭕は残る
        poll.apply(user, select(Mark::Maybe, &[1, 2])).unwrap();
        assert_eq!(
            poll.answer_of(user).unwrap(),
            [Mark::Yes, Mark::Maybe, Mark::Maybe]
        );

        poll.apply(user, select(Mark::Yes, &[])).unwrap();
        assert_eq!(
            poll.answer_of(user).unwrap(),
            [Mark::No, Mark::Maybe, Mark::Maybe]
        );

        poll.apply(user, AnswerChange::Withdraw).unwrap();
        assert_eq!(poll.answer_of(user), None);
    }

    #[test]
    fn best_candidate_prefers_yes_then_maybe() {
        let mut poll = poll(&["a", "b", "c"]);
        assert!(!poll.description().contains('👑'));

        poll.apply(UserId::new(10), select(Mark::Yes, &[0, 1]))
            .unwrap();
        poll.apply(UserId::new(20), select(Mark::Maybe, &[1, 2]))
            .unwrap();
        assert_eq!(poll.tallies(), [(1, 0, 1), (1, 1, 0), (0, 1, 1)]);

        let description = poll.description();
        let crowned = description
            .lines()
            .filter(|line| line.contains('👑'))
            .collect::<Vec<_>>();
        assert_eq!(crowned, ["2️⃣ **b**　⭕1 🔺1 ❌0 👑"]);
    }

    #[test]
    fn closed_or_full_polls_reject_answers() {
        let mut poll = poll(&["a"]);
        for id in 1..=MAX_RESPONDENTS as u64 {
            poll.apply(UserId::new(id), AnswerChange::All(Mark::Yes))
                .unwrap();
        }
        assert!(matches!(
            poll.apply(UserId::new(999), AnswerChange::All(Mark::Yes)),
            Err(PollError::Full)
        ));
        // 既に回答した人の変更は満員でも通る
        poll.apply(UserId::new(1), AnswerChange::All(Mark::No))
            .unwrap();

        poll.closed = true;
        assert!(matches!(
            poll.apply(UserId::new(1), AnswerChange::Withdraw),
            Err(PollError::Closed)
        ));
    }

    #[test]
    fn largest_poll_fits_discord_limits() {
        let utf16 = |text: &str| text.encode_utf16().count();
        // エスケープで2倍になる文字だけで埋めた最悪ケース
        let mut poll = poll(&[]);
        poll.title = "*".repeat(80);
        poll.candidates = vec!["*".repeat(MAX_LABEL_CHARS); MAX_CANDIDATES];
        poll.answers = (0..MAX_RESPONDENTS as u64)
            .map(|id| (UserId::new(u64::MAX - 1 - id), vec![Mark::Maybe; 10]))
            .collect();

        assert!(utf16(&poll.description()) <= 4096);
        assert!(utf16(&escape_markdown(&poll.title)) + utf16(TITLE_PREFIX) <= 256);
        assert!(utf16(&poll.panel_content(poll.answers[0].0)) <= 2000);
        assert_eq!(round_trip(&poll).as_ref(), Some(&poll));

        let message_id = serenity::MessageId::new(u64::MAX - 1);
        let panel = poll.panel_components(poll.answers[0].0, message_id, u64::MAX);
        for row in serde_json::to_value(panel).unwrap().as_array().unwrap() {
            for component in row["components"].as_array().unwrap() {
                assert!(component["custom_id"].as_str().unwrap().len() <= 100);
            }
        }
    }

    #[test]
    fn panel_preselects_the_current_answer() {
        let user = UserId::new(10);
        let mut poll = poll(&["a", "b"]);
        poll.apply(user, select(Mark::Yes, &[1])).unwrap();

        let panel =
            serde_json::to_value(poll.panel_components(user, serenity::MessageId::new(5), 7))
                .unwrap();
        let yes = &panel[0]["components"][0];
        assert_eq!(yes["custom_id"], "chosei:yes:5:7");
        assert_eq!(yes["min_values"], 0);
        assert_eq!(yes["max_values"], 2);
        assert_eq!(yes["options"][0]["default"], false);
        assert_eq!(yes["options"][1]["default"], true);
        assert_eq!(
            Action::parse("chosei:yes:5:7"),
            Some(Action::Select(Mark::Yes, serenity::MessageId::new(5)))
        );
    }

    #[test]
    fn polls_posted_before_the_delete_button_are_still_readable() {
        let poll = poll(&["a"]);
        let embed = serde_json::to_value(poll.embed()).unwrap();
        let mut rows = serde_json::to_value(poll.components()).unwrap();
        let buttons = rows[0]["components"].as_array_mut().unwrap();
        assert_eq!(buttons.pop().unwrap()["custom_id"], "chosei:delete:1");
        let parsed = Poll::parse(
            &serde_json::from_value(embed).unwrap(),
            &serde_json::from_value::<Vec<serenity::ActionRow>>(rows).unwrap(),
        );
        assert_eq!(parsed, Some(poll));
    }

    #[test]
    fn deleting_asks_first_and_mentions_lost_answers() {
        let confirmation = |poll: &Poll| {
            let message = delete_confirmation(Some(poll), serenity::MessageId::new(5), poll.owner);
            serde_json::to_value(message).unwrap()
        };
        assert_eq!(
            Action::parse("chosei:delete:1"),
            Some(Action::AskDelete(UserId::new(1)))
        );

        let mut poll = poll(&["a"]);
        assert!(!confirmation(&poll)["content"]
            .as_str()
            .unwrap()
            .contains("回答"));
        poll.apply(UserId::new(10), AnswerChange::All(Mark::Yes))
            .unwrap();
        let message = confirmation(&poll);
        assert!(message["content"].as_str().unwrap().contains("1人分の回答"));
        let id = &message["components"][0]["components"][0]["custom_id"];
        assert_eq!(
            Action::parse(id.as_str().unwrap()),
            Some(Action::ConfirmDelete(
                serenity::MessageId::new(5),
                UserId::new(1)
            ))
        );
    }

    #[test]
    fn unreadable_polls_can_still_be_deleted() {
        // 埋め込みを非表示にされた投稿には、ボタンだけが残る
        let rows = serde_json::to_value(poll(&["a"]).components()).unwrap();
        assert!(Poll::parse(
            &serde_json::from_value(serde_json::json!({})).unwrap(),
            &serde_json::from_value::<Vec<serenity::ActionRow>>(rows.clone()).unwrap(),
        )
        .is_none());
        let id = rows[0]["components"][2]["custom_id"].as_str().unwrap();
        let Some(Action::AskDelete(owner)) = Action::parse(id) else {
            panic!("{id} should ask for deletion");
        };

        let message = delete_confirmation(None, serenity::MessageId::new(5), owner);
        let message = serde_json::to_value(message).unwrap();
        let id = &message["components"][0]["components"][0]["custom_id"];
        assert_eq!(
            Action::parse(id.as_str().unwrap()),
            Some(Action::ConfirmDelete(serenity::MessageId::new(5), owner))
        );
    }

    #[test]
    fn unrelated_or_malformed_custom_ids_are_ignored() {
        for id in [
            "nightslot:1:users",
            "chosei",
            "chosei:close",
            "chosei:close:0",
            "chosei:close:x",
            "chosei:confirmdelete:0:1",
            "chosei:confirmdelete:5",
            "chosei:confirmdelete:5:0",
            "chosei:unknown:1",
        ] {
            assert_eq!(Action::parse(id), None, "{id}");
        }
    }

    #[test]
    fn candidates_are_cleaned_and_limited() {
        assert_eq!(
            parse_candidates("  1/10  21:00 \n\n1/11\r\n1/11\n").unwrap(),
            ["1/10 21:00", "1/11"]
        );
        assert!(parse_candidates(" \n　\n").is_err());
        assert!(parse_candidates(&"あ".repeat(MAX_LABEL_CHARS + 1)).is_err());

        let lines = |count: usize| {
            (0..count)
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(parse_candidates(&lines(10)).unwrap().len(), 10);
        assert!(parse_candidates(&lines(11)).is_err());
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    #[test]
    fn default_candidates_list_a_week_from_the_start_date() {
        let candidates = default_candidates(date(2026, 12, 31), Some("21:00〜"));
        let lines = candidates.lines().collect::<Vec<_>>();
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0], "12/31(木) 21:00〜");
        assert_eq!(lines[1], "1/1(金) 21:00〜");
        assert_eq!(
            default_candidates(date(2026, 12, 31), None).lines().next(),
            Some("12/31(木)")
        );
    }

    #[test]
    fn today_is_in_japan_time() {
        // UTCでは12/29だが、日本では12/30
        let now = "2026-12-29T15:30:00Z".parse::<DateTime<Utc>>().unwrap();
        assert_eq!(japan_today(now), date(2026, 12, 30));
    }

    #[test]
    fn start_date_accepts_common_spellings() {
        let today = date(2026, 12, 29);
        for input in [
            "1/10",
            "01/10",
            " 1/10(日) ",
            "１／１０（日）",
            "1月10日",
            "1-10",
            "2027/1/10",
            "2027-01-10",
            "2027年1月10日",
        ] {
            assert_eq!(
                parse_start_date(input, today),
                Some(date(2027, 1, 10)),
                "{input}"
            );
        }
        assert_eq!(parse_start_date("12/29", today), Some(today));
        assert_eq!(
            parse_start_date("12/28", today),
            Some(date(2027, 12, 28)),
            "年を省略した過ぎた日付は翌年とみなす"
        );
    }

    #[test]
    fn start_date_rejects_invalid_past_or_distant_dates() {
        let today = date(2026, 12, 29);
        for input in [
            "",
            "来週",
            "10",
            "13/1",
            "2/30",
            "2026/12/28",
            "2099/1/1",
            "262142/12/31",
            "4294967295/1/1",
            "1/2/3/4",
        ] {
            assert_eq!(parse_start_date(input, today), None, "{input}");
        }
    }

    #[test]
    fn start_date_suggestions_follow_the_input() {
        let today = date(2026, 12, 29);
        let labels = |partial| {
            start_date_suggestions(partial, today)
                .into_iter()
                .map(date_label)
                .collect::<Vec<_>>()
        };

        let initial = labels("");
        assert_eq!(initial.len(), MAX_AUTOCOMPLETE_CHOICES);
        assert_eq!(initial[0], "12/29(火)");

        // 完全一致を先頭に、続けて前方一致を並べる
        assert_eq!(labels("1/2")[..3], ["1/2(土)", "1/20(水)", "1/21(木)"]);
        assert_eq!(labels("１月３")[..2], ["1/3(日)", "1/30(土)"]);
        assert_eq!(labels("2027/3/6"), ["3/6(土)"]);
        assert!(labels("来週").is_empty());
    }

    #[test]
    fn command_and_modal_fit_discord_limits() {
        let command = serde_json::to_value(chosei().create_as_slash_command().unwrap()).unwrap();
        assert_eq!(command["name"], "chousei");
        assert!(command["description"].as_str().unwrap().chars().count() <= 100);
        assert_eq!(command["options"][0]["name"], "イベント名");
        assert_eq!(command["options"][0]["required"], false);
        assert_eq!(command["options"][1]["name"], "開始日");
        assert_eq!(command["options"][1]["required"], false);
        assert_eq!(command["options"][1]["autocomplete"], true);
        assert_eq!(command["options"][2]["name"], "時刻");
        assert_eq!(command["options"][2]["required"], false);

        let defaults = ChoseiModal {
            candidates: default_candidates(date(2026, 12, 20), Some(&"あ".repeat(20))),
        };
        let modal = <ChoseiModal as poise::Modal>::create(Some(defaults), "1".to_string());
        let modal = serde_json::to_value(modal).unwrap();
        let input = &modal["data"]["components"][0]["components"][0];
        assert!(modal["data"]["title"].as_str().unwrap().chars().count() <= 45);
        assert!(input["label"].as_str().unwrap().chars().count() <= 45);
        assert!(input["value"].as_str().unwrap().chars().count() <= 1000);
    }
}
