"use strict";

const MAX_PICKS = 10;
const MONTHS_AHEAD = 24;
const WEEKDAYS = ["日", "月", "火", "水", "木", "金", "土"];
const PRESETS = ["", "19:00〜", "20:00〜", "21:00〜", "22:00〜"];
const MONTH_NAMES = [
  "睦月", "如月", "弥生", "卯月", "皐月", "水無月",
  "文月", "葉月", "長月", "神無月", "霜月", "師走",
];

// 手描きの丸。日付ごとに書き癖を変える
const STROKES = [
  "M60 8C30 2 7 22 7 51c0 28 22 43 47 42 27-1 41-23 39-47C91 21 70 4 40 11",
  "M29 15C52 1 85 12 93 40c7 28-14 53-45 53C19 93 2 69 8 42 12 21 31 7 59 10",
  "M73 14C49 1 17 9 8 38c-8 28 13 55 42 56 29 0 48-22 43-50C89 21 69 8 46 8",
  "M40 8C70 1 95 21 94 50c-1 29-24 45-49 43C18 91 4 70 7 45 10 22 32 6 63 12",
];

// ---- 月ごとの配色と絵 ------------------------------------------------------

const LIGHT = { onMark: "#ffffff", sunday: "#a00d2a", saturday: "#173a98", scheme: "light" };
const DARK = { sunday: "#ffb9ab", saturday: "#b4d9ff", scheme: "dark" };

/** 中心から等間隔に並ぶ円 */
const ring = (count, x, y, distance, radius, colors, turn = -90) =>
  Array.from({ length: count }, (_, i) => {
    const angle = ((turn + (360 / count) * i) * Math.PI) / 180;
    return [
      x + distance * Math.cos(angle),
      y + distance * Math.sin(angle),
      radius,
      colors[i % colors.length],
    ];
  });

const dots = (color, points) => points.map(([x, y, r]) => [x, y, r, color]);

// 絵は [cx, cy, r, 色] の並び。後ろのものほど手前に描く
const SEASONS = [
  {
    // 初日の出
    ...LIGHT, sky: "#f6b89e", sheet: "#fbe3d6", ink: "#43101f", mark: "#d6281c",
    art: [
      [300, 500, 345, "#f9c7af"], [300, 500, 270, "#fcdac8"], [300, 500, 196, "#e5341f"],
      [300, 1260, 660, "#43101f"],
      ...dots("#e5341f", [[300, 640, 17], [300, 682, 14], [300, 718, 11], [300, 749, 8], [300, 774, 6]]),
      ...dots("#fff6f0", [[96, 330, 9], [124, 312, 9], [152, 330, 9], [470, 262, 7], [492, 248, 7], [514, 262, 7]]),
    ],
  },
  {
    // 梅
    ...LIGHT, sky: "#ee86a6", sheet: "#f9c6d5", ink: "#4d0b28", mark: "#c1123f",
    art: [
      ...ring(5, 300, 470, 128, 128, ["#fff3f6", "#ffe3eb"]),
      [300, 470, 74, "#ffc1d3"], [300, 470, 34, "#f3b61f"],
      ...ring(5, 300, 470, 98, 11, ["#f3b61f"], -54),
      ...dots("#c1123f", [[92, 742, 42], [150, 800, 28], [508, 176, 34]]),
      ...dots("#fff3f6", [[480, 780, 14], [104, 250, 10], [530, 690, 8]]),
    ],
  },
  {
    // ひな人形
    ...LIGHT, sky: "#f7a08f", sheet: "#ffe27a", ink: "#33260c", mark: "#cc2f1b",
    art: [
      [300, 500, 262, "#ffd23f"],
      [178, 700, 168, "#27457c"], [422, 700, 168, "#cc2f1b"],
      [178, 428, 88, "#33260c"], [422, 436, 100, "#33260c"],
      [178, 456, 74, "#fff1e2"], [422, 456, 74, "#fff1e2"],
      [178, 336, 26, "#33260c"], [422, 352, 22, "#ffd23f"],
      ...dots("#33260c", [[154, 452, 6], [202, 452, 6], [398, 452, 6], [446, 452, 6]]),
      ...dots("#f9a08f", [[138, 478, 13], [218, 478, 13], [382, 478, 13], [462, 478, 13]]),
      [300, 746, 30, "#fff1e2"],
    ],
  },
  {
    // 花見だんご
    ...LIGHT, sky: "#7dbfe8", sheet: "#cfe7f7", ink: "#14284b", mark: "#d11a56",
    art: [
      ...dots("#8a5a34", [[300, 800, 10], [300, 830, 10], [300, 860, 10], [300, 890, 10]]),
      [300, 672, 122, "#8fc26a"], [300, 452, 122, "#fffaf0"], [300, 232, 122, "#ff9dbb"],
      [262, 634, 26, "#b4dc93"], [262, 414, 26, "#ffffff"], [262, 194, 26, "#ffc4d5"],
      ...dots("#ffd0de", [
        [88, 330, 20], [120, 350, 14], [510, 520, 22], [482, 546, 14],
        [84, 640, 16], [524, 270, 15], [150, 800, 18], [470, 772, 12],
      ]),
    ],
  },
  {
    // こいのぼり
    ...LIGHT, sky: "#6cc6dc", sheet: "#c3e59a", ink: "#12331f", mark: "#c4261a",
    art: [
      ...dots("#1c6f86", [[560, 300, 100], [560, 470, 100], [560, 640, 100]]),
      ...dots("#2f93a8", [[480, 215, 100], [480, 385, 100], [480, 555, 100], [480, 725, 100]]),
      ...dots("#fdf6e3", [[405, 300, 100], [405, 470, 100], [405, 640, 100]]),
      [170, 470, 290, "#134a63"], [150, 470, 252, "#1c6f86"],
      [215, 420, 104, "#fdf6e3"], [215, 420, 62, "#12222b"], [238, 394, 19, "#fdf6e3"],
      [30, 560, 46, "#c4261a"],
      ...dots("#fdf6e3", [[90, 120, 36], [140, 128, 26]]),
    ],
  },
  {
    // あじさい
    ...LIGHT, sky: "#8d88de", sheet: "#d3cdf5", ink: "#211a52", mark: "#c01557",
    art: [
      [130, 700, 150, "#2f7d62"], [478, 716, 140, "#3f9674"],
      ...ring(8, 300, 450, 172, 82, ["#5a6fe0", "#a77be6", "#7f93f0", "#c79cf0"]),
      ...ring(4, 300, 450, 80, 82, ["#93a8ff", "#e0b8f7"], -45),
      [300, 450, 34, "#fdf4ff"],
      ...dots("#e8ecff", [[92, 210, 15], [512, 190, 19], [548, 330, 11]]),
    ],
  },
  {
    // 入道雲と海
    ...LIGHT, sky: "#1f9fdd", sheet: "#a5e0f5", ink: "#06304a", mark: "#c4261a",
    art: [
      [442, 236, 92, "#ffd23f"],
      ...dots("#d9f1fb", [[190, 420, 110], [420, 520, 120], [90, 590, 120]]),
      ...dots("#ffffff", [
        [290, 360, 116], [180, 500, 112], [340, 500, 132], [470, 600, 112],
        [70, 660, 110], [240, 640, 140], [390, 660, 124],
      ]),
      [300, 1360, 660, "#0b6fae"], [300, 1430, 660, "#06304a"],
      ...dots("#ffffff", [[130, 776, 7], [170, 770, 5], [452, 790, 7], [492, 784, 5], [300, 746, 5]]),
    ],
  },
  {
    // 花火
    ...DARK, sky: "#10143f", sheet: "#232a6b", ink: "#eef0ff", mark: "#ff8552", onMark: "#10143f",
    art: [
      [300, 460, 286, "#1a2060"], [300, 460, 178, "#2b3286"],
      ...ring(9, 300, 460, 222, 44, ["#ff8552", "#ffd23f", "#ff5f8f"]),
      ...ring(6, 300, 460, 112, 32, ["#fff3c9", "#ff8552"], -60),
      [300, 460, 52, "#ffd23f"],
    ],
  },
  {
    // 月見だんご
    ...DARK, sky: "#1b3140", sheet: "#2a4a5c", ink: "#f8ecc8", mark: "#ffb43a", onMark: "#1b3140",
    art: [
      [300, 400, 222, "#ffdf85"],
      ...dots("#f7cd66", [[214, 320, 36], [396, 360, 24], [220, 470, 20]]),
      ...dots("#e8dcc0", [[156, 760, 74], [300, 760, 74], [444, 760, 74]]),
      ...dots("#f6edd6", [[228, 640, 74], [372, 640, 74]]),
      [300, 520, 74, "#fffaf0"],
      ...dots("#f8ecc8", [
        [72, 150, 6], [540, 190, 8], [520, 560, 5], [60, 520, 6],
        [92, 620, 4], [470, 96, 5], [556, 430, 4], [44, 330, 4],
      ]),
    ],
  },
  {
    // ぶどう
    ...LIGHT, sky: "#e9a531", sheet: "#f7d384", ink: "#3a1446", mark: "#a4123f",
    art: [
      [226, 206, 82, "#5f8a34"], [372, 196, 92, "#7aa843"],
      ...[5, 4, 3, 2, 1].flatMap((count, row) =>
        Array.from({ length: count }, (_, i) => [
          300 + (i - (count - 1) / 2) * 104, 326 + row * 92, 62,
          ["#6b2c86", "#8a3fa5", "#54206d", "#9d57b8"][(i * 2 + row) % 4],
        ])),
      [300, 130, 14, "#5b3a1a"],
    ],
  },
  {
    // みみずく
    ...DARK, sky: "#c2491f", sheet: "#7d2114", ink: "#ffe9d2", mark: "#ffb02e", onMark: "#4a120a",
    art: [
      [150, 262, 58, "#5a2413"], [450, 262, 58, "#5a2413"],
      [300, 760, 270, "#5a2413"], [300, 420, 216, "#6f3019"],
      [300, 790, 180, "#e8b27a"],
      ...dots("#c98a50", [[236, 720, 24], [300, 720, 24], [364, 720, 24]]),
      ...dots("#ffe9d2", [[204, 400, 104], [396, 400, 104]]),
      ...dots("#ffb02e", [[204, 400, 70], [396, 400, 70]]),
      ...dots("#2a0d08", [[204, 400, 42], [396, 400, 42]]),
      ...dots("#ffffff", [[222, 382, 12], [414, 382, 12]]),
      [300, 498, 26, "#ffb02e"],
    ],
  },
  {
    // 雪だるま
    ...DARK, sky: "#0f4038", sheet: "#17594e", ink: "#f0faf4", mark: "#ff8f78", onMark: "#0f2f2a",
    art: [
      [300, 1290, 540, "#d5ebe3"],
      [300, 674, 196, "#ffffff"], [300, 388, 142, "#ffffff"],
      ...dots("#14302b", [[250, 366, 15], [350, 366, 15], [300, 610, 13], [300, 672, 13], [300, 734, 13]]),
      [300, 412, 22, "#ff8f3c"],
      ...dots("#ffc9bd", [[214, 416, 20], [386, 416, 20]]),
      ...dots("#f0faf4", [
        [84, 280, 13], [510, 220, 17], [130, 520, 9], [534, 470, 10],
        [440, 110, 9], [96, 90, 11], [70, 700, 12],
      ]),
    ],
  },
];
const CIRCLES = Math.max(...SEASONS.map((season) => season.art.length));

// ---- 日付 --------------------------------------------------------------------

// 日付は "2027-01-10" の文字列で持ち、計算だけUTCで行って時差の影響を受けないようにする
const toKey = (date) => date.toISOString().slice(0, 10);
const at = (year, month, day) => new Date(Date.UTC(year, month, day));
const fromKey = (key) => new Date(`${key}T00:00:00Z`);
const addDays = (key, days) => {
  const date = fromKey(key);
  date.setUTCDate(date.getUTCDate() + days);
  return toKey(date);
};

/** その年の祝日（2022年以降の法令に基づく） */
const holidaysOf = (() => {
  const cache = new Map();
  return (year) => {
    if (cache.has(year)) return cache.get(year);
    const days = new Map();
    const add = (month, day, name) => days.set(toKey(at(year, month - 1, day)), name);
    const monday = (month, nth) =>
      1 + ((8 - at(year, month - 1, 1).getUTCDay()) % 7) + (nth - 1) * 7;
    const equinox = (base) =>
      Math.floor(base + 0.242194 * (year - 1980)) - Math.floor((year - 1980) / 4);

    add(1, 1, "元日");
    add(1, monday(1, 2), "成人の日");
    add(2, 11, "建国記念の日");
    add(2, 23, "天皇誕生日");
    add(3, equinox(20.8431), "春分の日");
    add(4, 29, "昭和の日");
    add(5, 3, "憲法記念日");
    add(5, 4, "みどりの日");
    add(5, 5, "こどもの日");
    add(7, monday(7, 3), "海の日");
    add(8, 11, "山の日");
    add(9, monday(9, 3), "敬老の日");
    add(9, equinox(23.2488), "秋分の日");
    add(10, monday(10, 2), "スポーツの日");
    add(11, 3, "文化の日");
    add(11, 23, "勤労感謝の日");

    for (const key of [...days.keys()]) {
      if (fromKey(key).getUTCDay() === 0) {
        let substitute = addDays(key, 1);
        while (days.has(substitute)) substitute = addDays(substitute, 1);
        days.set(substitute, "振替休日");
      }
      const between = addDays(key, 1);
      if (!days.has(between) && days.has(addDays(key, 2)) && fromKey(between).getUTCDay() !== 0) {
        days.set(between, "国民の休日");
      }
    }
    cache.set(year, days);
    return days;
  };
})();

// ---- 状態 --------------------------------------------------------------------

const $ = (id) => document.getElementById(id);
const token = location.hash.slice(1);
const storageKey = `chosei:${token.slice(0, 16)}`;

const state = {
  today: toKey(new Date(Date.now() + 9 * 60 * 60 * 1000)),
  year: 0,
  month: 0,
  focused: "",
  time: "",
  /** @type {{id: number, date: string, time: string}[]} time が空なら共通の時刻を使う */
  picks: [],
  posting: false,
  /** 初期値を読み込み終えたか。それまでは下書きを上書きしない */
  loaded: false,
};
let nextId = 1;
/** カレンダーで外した日の、時刻つきの候補。同じ日を選び直したら戻す */
const removed = new Map();

const isPicked = (key) => state.picks.some((pick) => pick.date === key);
const monthIndex = (key) => {
  const date = fromKey(key);
  return date.getUTCFullYear() * 12 + date.getUTCMonth();
};
const lastMonth = () => monthIndex(state.today) + MONTHS_AHEAD;
const canShow = (index) => index >= monthIndex(state.today) && index <= lastMonth();

const dateParts = (key) => {
  const date = fromKey(key);
  return {
    day: `${date.getUTCMonth() + 1}/${date.getUTCDate()}`,
    weekday: WEEKDAYS[date.getUTCDay()],
  };
};
const labelOf = (pick) => {
  const { day, weekday } = dateParts(pick.date);
  return `${day}(${weekday}) ${pick.time.trim() || state.time.trim()}`.trim();
};

const save = () => {
  if (!state.loaded) return;
  try {
    sessionStorage.setItem(storageKey, JSON.stringify({
      title: $("title").value, time: state.time, picks: state.picks,
    }));
  } catch {
    // 保存できなくても、このまま作成は続けられる
  }
};

const restore = () => {
  try {
    return JSON.parse(sessionStorage.getItem(storageKey));
  } catch {
    return null;
  }
};

const discard = () => {
  try {
    sessionStorage.removeItem(storageKey);
  } catch {
    // 消せなくても投稿は終わっているので、失敗として扱わない
  }
};

// ---- 描画 --------------------------------------------------------------------

const svg = (markup, viewBox) => {
  const element = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  element.setAttribute("viewBox", viewBox);
  element.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", markup);
  path.setAttribute("pathLength", "1");
  element.append(path);
  return element;
};

const icon = (markup) => {
  const element = svg(markup, "0 0 24 24");
  element.firstChild.removeAttribute("pathLength");
  return element;
};

const setupArt = () => {
  for (let i = 0; i < CIRCLES; i += 1) {
    const circle = document.createElementNS("http://www.w3.org/2000/svg", "circle");
    circle.style.setProperty("--i", i);
    $("art").append(circle);
  }
};

const paintSeason = () => {
  const season = SEASONS[state.month];
  const root = document.documentElement.style;
  for (const [name, value] of Object.entries({
    "--sky": season.sky, "--sheet": season.sheet, "--ink": season.ink, "--mark": season.mark,
    "--on-mark": season.onMark, "--sunday": season.sunday, "--saturday": season.saturday,
    "color-scheme": season.scheme,
  })) root.setProperty(name, value);
  document.querySelector("meta[name=theme-color]").content = season.sky;

  [...$("art").children].forEach((circle, i) => {
    // 使わない円は、絵の中の円の陰で小さくたたんでおく
    const [x, y, r, fill] = season.art[i] ?? [300, 450, 0, season.sky];
    circle.style.setProperty("cx", `${x}px`);
    circle.style.setProperty("cy", `${y}px`);
    circle.style.setProperty("r", `${r}px`);
    circle.style.setProperty("fill", fill);
  });
  $("poster-month").textContent = state.month + 1;
  $("poster-name").textContent = MONTH_NAMES[state.month];
};

const dayClass = (key) => {
  const weekday = fromKey(key).getUTCDay();
  if (weekday === 0 || holidaysOf(fromKey(key).getUTCFullYear()).has(key)) return "is-sunday";
  return weekday === 6 ? "is-saturday" : "";
};

const daysInView = () => {
  const count = at(state.year, state.month + 1, 0).getUTCDate();
  return Array.from({ length: count }, (_, i) => toKey(at(state.year, state.month, i + 1)));
};

const renderMonth = () => {
  const keys = daysInView();
  if (!keys.includes(state.focused)) {
    state.focused = keys.find((key) => key >= state.today) ?? keys[0];
  }
  $("month-label").textContent = `${state.year}年${state.month + 1}月`;
  const index = state.year * 12 + state.month;
  $("previous").setAttribute("aria-disabled", String(!canShow(index - 1)));
  $("next").setAttribute("aria-disabled", String(!canShow(index + 1)));

  const cells = [...Array(fromKey(keys[0]).getUTCDay()).fill(null), ...keys];
  const rows = [];
  // 週の数が変わっても画面が上下しないよう、常に6週ぶんの高さを取る
  for (let week = 0; week < 6; week += 1) {
    const row = document.createElement("tr");
    for (let weekday = 0; weekday < 7; weekday += 1) {
      const cell = document.createElement("td");
      const key = cells[week * 7 + weekday];
      if (key) cell.append(dayButton(key));
      row.append(cell);
    }
    rows.push(row);
  }
  $("days").replaceChildren(...rows);
};

const dayButton = (key) => {
  const date = fromKey(key);
  const button = document.createElement("button");
  const holiday = holidaysOf(date.getUTCFullYear()).get(key);
  button.type = "button";
  button.className = `day ${dayClass(key)}`;
  button.dataset.date = key;
  button.tabIndex = key === state.focused ? 0 : -1;
  button.textContent = date.getUTCDate();
  button.setAttribute(
    "aria-label",
    `${date.getUTCMonth() + 1}月${date.getUTCDate()}日 ${WEEKDAYS[date.getUTCDay()]}曜日${holiday ? ` ${holiday}` : ""}`,
  );
  button.setAttribute("aria-pressed", String(isPicked(key)));
  if (holiday) button.title = holiday;
  if (key < state.today) button.setAttribute("aria-disabled", "true");
  if (key === state.today) button.setAttribute("aria-current", "date");
  const stroke = (date.getUTCDate() * 7 + date.getUTCMonth()) % STROKES.length;
  button.append(svg(STROKES[stroke], "0 0 100 100"));
  return button;
};

const syncDays = () => {
  for (const button of $("days").querySelectorAll(".day")) {
    const picked = isPicked(button.dataset.date);
    const wasPicked = button.getAttribute("aria-pressed") === "true";
    if (picked !== wasPicked) button.classList.toggle("is-drawn", picked);
    button.setAttribute("aria-pressed", String(picked));
  }
};

const renderPicks = () => {
  state.picks.sort((a, b) => a.date.localeCompare(b.date) || a.id - b.id);
  const list = $("picks");
  const rows = new Map([...list.children].map((row) => [Number(row.dataset.id), row]));
  for (const [id, row] of rows) {
    if (!state.picks.some((pick) => pick.id === id)) row.remove();
  }
  // 入力中の欄を作り直さないよう、既存の行はそのまま使う
  state.picks.forEach((pick, i) => {
    const row = rows.get(pick.id) ?? pickRow(pick);
    row.querySelector("input").placeholder = state.time.trim() || "時刻なし";
    if (list.children[i] !== row) list.insertBefore(row, list.children[i] ?? null);
  });
  $("count").textContent = state.picks.length;
  $("peek-count").textContent = state.picks.length;
  $("empty").hidden = state.picks.length > 0;
  $("hint").hidden = state.picks.length === 0;
  labelPeek();
  syncPost();
  for (const preset of $("presets").children) {
    preset.setAttribute("aria-pressed", String(preset.value === state.time.trim()));
  }
  save();
};

const pickRow = (pick) => {
  const { day, weekday } = dateParts(pick.date);
  const spoken = `${day.replace("/", "月")}日`;
  const row = document.createElement("li");
  row.className = "pick";
  row.dataset.id = pick.id;

  const date = document.createElement("span");
  date.className = "pick__date";
  const small = document.createElement("small");
  small.textContent = weekday;
  date.append(day, small);

  const time = document.createElement("input");
  time.type = "text";
  time.maxLength = 20;
  time.autocomplete = "off";
  time.enterKeyHint = "done";
  time.value = pick.time;
  time.setAttribute("aria-label", `${spoken}の時刻`);
  time.addEventListener("input", () => {
    pick.time = time.value;
    say("");
    save();
  });

  const button = (label, markup, action) => {
    const element = document.createElement("button");
    element.type = "button";
    element.setAttribute("aria-label", label);
    element.append(icon(markup));
    element.addEventListener("click", action);
    return element;
  };
  row.append(
    date,
    time,
    button(`${spoken}に別の時刻を足す`, "M12 5v14M5 12h14", () => {
      const added = addPick(pick.date);
      if (!added) return;
      update();
      $("picks").querySelector(`[data-id="${added.id}"] input`).focus();
    }),
    button(`${spoken}を外す`, "m6 6 12 12M18 6 6 18", () => {
      const index = state.picks.indexOf(pick);
      state.picks.splice(index, 1);
      update();
      const neighbor = $("picks").children[Math.min(index, state.picks.length - 1)];
      (neighbor?.querySelector("button:last-child") ?? $("post")).focus();
    }),
  );
  return row;
};

const say = (message) => {
  $("message").textContent = message;
  labelPeek();
};

/** 下の帯には、押すと何ができるかを書く。知らせがあるときはそちらを優先する */
const labelPeek = () => {
  $("peek-label").textContent = $("message").textContent
    || (state.picks.length > 0 ? "時刻を決めて投稿へ" : "日付を選んでください");
};

/** 投稿できる状態かどうかを、ボタンの見た目と読み上げに反映する */
const syncPost = () => {
  const ready = $("title").value.trim() !== "" && state.picks.length > 0;
  $("post").classList.toggle("is-posting", state.posting);
  // disabledにすると押しても理由が分からないので、押せるままにして足りない所へ案内する
  $("post").setAttribute("aria-disabled", String(state.posting || !ready));
};

const update = () => {
  say("");
  syncDays();
  renderPicks();
};

// ---- 操作 --------------------------------------------------------------------

const refuse = () => {
  for (const count of document.querySelectorAll(".slip__count")) {
    count.classList.remove("is-full");
    void count.offsetWidth; // 続けて押しても、毎回最初から揺らす
    count.classList.add("is-full");
  }
  say(`候補は${MAX_PICKS}個までです。`);
};

const addPick = (date) => {
  if (state.picks.length >= MAX_PICKS) {
    refuse();
    return null;
  }
  const pick = { id: nextId, date, time: "" };
  nextId += 1;
  state.picks.push(pick);
  return pick;
};

/** 日付を候補に入れる。外したときに時刻が付いていた日は、時刻ごと戻す */
const addDay = (key) => {
  const before = removed.get(key);
  const room = MAX_PICKS - state.picks.length;
  if (!before || room <= 0) return addPick(key) !== null;
  removed.delete(key);
  state.picks.push(...before.slice(0, room));
  return before.length <= room;
};

const removeDays = (keys, name) => {
  let hadTimes = false;
  for (const key of keys) {
    const picks = state.picks.filter((pick) => pick.date === key);
    if (picks.length > 1 || picks.some((pick) => pick.time.trim())) {
      removed.set(key, picks);
      hadTimes = true;
    }
  }
  state.picks = state.picks.filter((pick) => !keys.includes(pick.date));
  update();
  if (hadTimes) say(`${name}を外しました。選び直すと、時刻も戻ります。`);
};

const toggleDay = (key) => {
  if (key < state.today) return;
  if (isPicked(key)) {
    removeDays([key], dateParts(key).day);
    return;
  }
  const complete = addDay(key);
  update();
  if (!complete) refuse();
};

const toggleWeekday = (weekday) => {
  const keys = daysInView()
    .filter((key) => key >= state.today && fromKey(key).getUTCDay() === weekday);
  if (keys.length === 0) return;
  if (keys.every(isPicked)) {
    removeDays(keys, `${WEEKDAYS[weekday]}曜日`);
    return;
  }
  const complete = keys.filter((key) => !isPicked(key)).every(addDay);
  update();
  if (!complete) refuse();
};

const showMonth = (index, focused = "") => {
  if (!canShow(index)) return false;
  const current = state.year * 12 + state.month;
  if (index !== current) {
    const page = $("page");
    page.style.setProperty("--direction", index > current ? 1 : -1);
    page.classList.remove("is-turning");
    void page.offsetWidth;
    page.classList.add("is-turning");
  }
  state.year = Math.floor(index / 12);
  state.month = index % 12;
  state.focused = focused;
  paintSeason();
  renderMonth();
  return true;
};

const moveFocus = (key) => {
  if (monthIndex(key) !== state.year * 12 + state.month) {
    if (!showMonth(monthIndex(key), key)) return;
  } else {
    state.focused = key;
    for (const button of $("days").querySelectorAll(".day")) {
      button.tabIndex = button.dataset.date === key ? 0 : -1;
    }
  }
  $("days").querySelector(`[data-date="${key}"]`).focus();
};

const moveByMonth = (key, months) => {
  const date = fromKey(key);
  const last = at(date.getUTCFullYear(), date.getUTCMonth() + months + 1, 0).getUTCDate();
  return toKey(at(
    date.getUTCFullYear(), date.getUTCMonth() + months, Math.min(date.getUTCDate(), last),
  ));
};

const KEYS = {
  ArrowLeft: (key) => addDays(key, -1),
  ArrowRight: (key) => addDays(key, 1),
  ArrowUp: (key) => addDays(key, -7),
  ArrowDown: (key) => addDays(key, 7),
  Home: (key) => addDays(key, -fromKey(key).getUTCDay()),
  End: (key) => addDays(key, 6 - fromKey(key).getUTCDay()),
  PageUp: (key) => moveByMonth(key, -1),
  PageDown: (key) => moveByMonth(key, 1),
};

// ---- 通信 --------------------------------------------------------------------

const request = async (path, body) => {
  const response = await fetch(path, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
  const data = await response.json().catch(() => ({}));
  if (!response.ok) {
    const error = new Error(data.error ?? "うまくいきませんでした。もう一度試してください。");
    error.status = response.status;
    throw error;
  }
  return data;
};

const messageOf = (error) =>
  error.status ? error.message : "通信できませんでした。接続を確認して、もう一度試してください。";

/** 名前の長さに合わせて丸を引き伸ばす。線の太さは変えない */
const circleTitle = () => {
  const stroke = $("finale-stroke");
  const { width, height } = stroke.parentElement.getBoundingClientRect();
  let isX = false;
  const path = "M58 7C28 1 4 20 4 50c0 30 24 45 52 44 28-1 42-22 40-48C94 20 70 3 38 10"
    .replace(/-?\d+/g, (value) => {
      isX = !isX;
      return ` ${((value * (isX ? width : height)) / 100).toFixed(1)}`;
    });
  stroke.setAttribute("viewBox", `0 0 ${width} ${height}`);
  stroke.firstElementChild.setAttribute("d", path);
};

/** 押したボタンの丸を画面いっぱいに広げて、結果を見せる */
const showFinale = ({ title, text, url = "", retry = false, from = null }) => {
  const finale = $("finale");
  if (from) {
    const box = from.getBoundingClientRect();
    finale.style.setProperty("--x", `${box.left + box.width / 2}px`);
    finale.style.setProperty("--y", `${box.top + box.height / 2}px`);
    finale.style.setProperty("--from", `${box.width / 2}px`);
    finale.classList.add("is-opening");
  }
  $("finale-title").textContent = title;
  $("finale-text").textContent = text;
  $("finale-link").hidden = !url;
  if (url) $("finale-link").href = url;
  $("finale-retry").hidden = !retry;
  finale.hidden = false;
  circleTitle();
  $("page").inert = true;
  $("finale-title").focus();
};

const showExpired = () => showFinale({
  title: "使えないリンク",
  text: "投稿に使ったか、1時間が過ぎたか、\nBotの更新で無効になったリンクです。\nDiscordで /chousei をもう一度実行してください。",
});

const markTitle = (invalid) => {
  $("title").setAttribute("aria-invalid", String(invalid));
  $("title-error").hidden = !invalid;
  if (invalid) $("title").setAttribute("aria-describedby", "title-error");
  else $("title").removeAttribute("aria-describedby");
};

const submit = async () => {
  if (state.posting) return;
  const title = $("title").value.trim();
  if (!title) {
    markTitle(true);
    $("title").focus();
    return;
  }
  if (state.picks.length === 0) {
    say("カレンダーから、候補の日を選んでください。");
    return;
  }
  const candidates = state.picks.map(labelOf);
  const repeated = candidates.find((label, i) => candidates.indexOf(label) !== i);
  if (repeated) {
    say(`「${repeated}」が重なっています。時刻を変えてください。`);
    return;
  }

  const button = $("post");
  state.posting = true;
  syncPost();
  say("");
  try {
    const { url } = await request("/api/chosei/create", { token, title, candidates });
    discard();
    showFinale({ title, text: "チャンネルに投稿しました。", url, from: button });
  } catch (error) {
    if (error.status === 404) showExpired();
    else say(messageOf(error));
  } finally {
    state.posting = false;
    syncPost();
  }
};

// ---- 起動 --------------------------------------------------------------------

const setup = () => {
  setupArt();

  $("weekdays").append(...WEEKDAYS.map((name, weekday) => {
    const cell = document.createElement("th");
    cell.scope = "col";
    const button = document.createElement("button");
    button.type = "button";
    button.className = `weekday ${["is-sunday", "", "", "", "", "", "is-saturday"][weekday]}`;
    button.setAttribute("aria-label", `${name}曜日をまとめて選ぶ`);
    const pill = document.createElement("span");
    const text = document.createElement("b");
    text.textContent = name;
    pill.append(text);
    button.append(pill);
    button.addEventListener("click", () => toggleWeekday(weekday));
    cell.append(button);
    return cell;
  }));

  $("presets").append(...PRESETS.map((time) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "preset";
    button.value = time;
    button.textContent = time || "なし";
    button.addEventListener("click", () => {
      state.time = time;
      $("time").value = time;
      say("");
      renderPicks();
    });
    return button;
  }));

  $("time").addEventListener("input", () => {
    state.time = $("time").value;
    say("");
    renderPicks();
  });
  $("title").addEventListener("input", () => {
    markTitle(false);
    syncPost();
    save();
  });
  $("previous").addEventListener("click", () => showMonth(state.year * 12 + state.month - 1));
  $("next").addEventListener("click", () => showMonth(state.year * 12 + state.month + 1));
  $("days").addEventListener("click", (event) => {
    const day = event.target.closest(".day");
    if (!day) return;
    moveFocus(day.dataset.date);
    toggleDay(day.dataset.date);
  });
  $("days").addEventListener("keydown", (event) => {
    const day = event.target.closest(".day");
    const move = KEYS[event.key];
    if (!day || !move || event.altKey || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    moveFocus(move(day.dataset.date));
  });
  $("post").addEventListener("click", submit);
  const slip = document.querySelector(".slip");
  // 紙の上端が見えたら、のぞいているほうは引っ込める
  new IntersectionObserver(([entry]) => {
    $("peek").hidden = entry.isIntersecting;
  }, { rootMargin: "0px 0px -56px" }).observe(slip);
  $("peek").addEventListener("click", () => {
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    slip.scrollIntoView({ behavior: calm ? "auto" : "smooth" });
    $("slip-label").focus({ preventScroll: true });
  });
  $("finale-retry").addEventListener("click", () => location.reload());
};

const start = async () => {
  setup();
  showMonth(monthIndex(state.today));
  renderPicks();
  if (!token) {
    showExpired();
    return;
  }

  try {
    const session = await request("/api/chosei/session", { token });
    state.today = session.today;
    const saved = restore();
    state.time = saved?.time ?? session.time;
    state.picks = (saved?.picks ?? []).filter((pick) => pick.date >= state.today);
    nextId = Math.max(0, ...state.picks.map((pick) => pick.id)) + 1;
    $("title").value = saved?.title ?? session.title;
    $("time").value = state.time;
    state.loaded = true;
    showMonth(monthIndex(session.start), session.start);
    update();
  } catch (error) {
    if (error.status === 404) showExpired();
    else showFinale({ title: "読み込めませんでした", text: messageOf(error), retry: true });
  }
};

start();
