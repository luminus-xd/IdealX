use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use chrono::NaiveDate;
use rand::{rngs::OsRng, RngCore};

/// 作成ページのリンクの有効期限
pub const DRAFT_TTL: Duration = Duration::from_secs(60 * 60);
const MAX_DRAFTS: usize = 500;

/// `/chousei` を実行した人と場所、ページの初期値
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub owner_id: u64,
    pub guild_id: u64,
    pub channel_id: u64,
    pub title: String,
    pub start: NaiveDate,
    pub time: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimError {
    /// 期限切れ、作成済み、または再起動で失われた
    NotFound,
    /// 同じリンクからの投稿を処理している
    Busy,
}

struct Entry {
    draft: Draft,
    created_at: Instant,
    posting: bool,
}

/// 作成ページのリンクを管理する。リンクは短命なので、再起動で消えてもよい。
pub struct DraftStore {
    public_base_url: String,
    ttl: Duration,
    entries: Mutex<HashMap<String, Entry>>,
}

impl DraftStore {
    pub fn new(public_base_url: impl Into<String>, ttl: Duration) -> Self {
        Self {
            public_base_url: public_base_url.into(),
            ttl,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// 作成ページのURLを発行する。
    /// トークンはフラグメントに置き、サーバーや中継のログに残さない。
    pub fn issue(&self, draft: Draft) -> String {
        let mut bytes = [0_u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let token = bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let url = format!("{}/chosei#{token}", self.public_base_url);

        let mut entries = self.lock();
        entries.retain(|_, entry| entry.created_at.elapsed() < self.ttl);
        if entries.len() >= MAX_DRAFTS {
            let oldest = entries
                .iter()
                .min_by_key(|(_, entry)| entry.created_at)
                .map(|(token, _)| token.clone());
            if let Some(oldest) = oldest {
                entries.remove(&oldest);
            }
        }
        entries.insert(
            token,
            Entry {
                draft,
                created_at: Instant::now(),
                posting: false,
            },
        );
        url
    }

    pub fn get(&self, token: &str) -> Option<Draft> {
        self.lock()
            .get(token)
            .filter(|entry| entry.created_at.elapsed() < self.ttl)
            .map(|entry| entry.draft.clone())
    }

    /// 投稿の権利を取る。成功したら、必ず [`Self::finish`] で結果を返す。
    pub fn claim(&self, token: &str) -> Result<Draft, ClaimError> {
        let mut entries = self.lock();
        let entry = entries
            .get_mut(token)
            .filter(|entry| entry.created_at.elapsed() < self.ttl)
            .ok_or(ClaimError::NotFound)?;
        if entry.posting {
            return Err(ClaimError::Busy);
        }
        entry.posting = true;
        Ok(entry.draft.clone())
    }

    /// 投稿できたらリンクを使用済みにし、失敗ならもう一度試せるように戻す
    pub fn finish(&self, token: &str, posted: bool) {
        let mut entries = self.lock();
        if posted {
            entries.remove(token);
        } else if let Some(entry) = entries.get_mut(token) {
            entry.posting = false;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn draft() -> Draft {
        Draft {
            owner_id: 1,
            guild_id: 2,
            channel_id: 3,
            title: "新年会".to_string(),
            start: NaiveDate::from_ymd_opt(2027, 1, 10).unwrap(),
            time: "21:00〜".to_string(),
        }
    }

    pub fn token_of(url: &str) -> String {
        url.split_once('#').unwrap().1.to_string()
    }

    #[test]
    fn a_link_can_be_used_once_but_retried_after_a_failure() {
        let store = DraftStore::new("https://bot.example.com", DRAFT_TTL);
        let url = store.issue(draft());
        assert!(url.starts_with("https://bot.example.com/chosei#"));
        let token = token_of(&url);
        assert_eq!(token.len(), 64);

        assert_eq!(store.claim(&token), Ok(draft()));
        assert_eq!(store.claim(&token), Err(ClaimError::Busy));
        store.finish(&token, false);
        assert_eq!(store.claim(&token), Ok(draft()));
        store.finish(&token, true);
        assert_eq!(store.claim(&token), Err(ClaimError::NotFound));
        assert_eq!(store.get(&token), None);
    }

    #[test]
    fn expired_links_are_rejected() {
        let store = DraftStore::new("https://bot.example.com", Duration::ZERO);
        let token = token_of(&store.issue(draft()));
        assert_eq!(store.get(&token), None);
        assert_eq!(store.claim(&token), Err(ClaimError::NotFound));
    }

    #[test]
    fn the_number_of_links_is_capped() {
        let store = DraftStore::new("https://bot.example.com", DRAFT_TTL);
        for _ in 0..MAX_DRAFTS + 5 {
            store.issue(draft());
        }
        assert_eq!(store.lock().len(), MAX_DRAFTS);
    }
}
