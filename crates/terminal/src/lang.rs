//! The words of the terminal's own screens, in each language it speaks (`language`: auto from
//! `LC_ALL`, `LC_MESSAGES`, `LANG`; or ko, en, ja). One table a language, so a word missing in
//! one does not build.

use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
    Ja,
}

thread_local! {
    static NOW: Cell<Lang> = const { Cell::new(Lang::Ko) };
}

/// `language` as the settings have it: a language, or auto (the environment's).
pub fn resolve(setting: &str) -> Lang {
    match setting {
        "ko" => Lang::Ko,
        "en" => Lang::En,
        "ja" => Lang::Ja,
        _ => from_env(["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty()).as_deref()),
    }
}

fn from_env(locale: Option<&str>) -> Lang {
    match locale.map(|l| l.get(..2).unwrap_or(l)) {
        Some("ko") => Lang::Ko,
        Some("ja") => Lang::Ja,
        _ => Lang::En,
    }
}

pub fn set(lang: Lang) {
    NOW.with(|n| n.set(lang));
}

pub fn t() -> &'static Words {
    words(NOW.with(Cell::get))
}

pub struct Words {
    // The window.
    pub new_output: &'static str,
    pub picker_title: &'static str,
    pub bell: &'static str,
    pub find_none: &'static str,
    pub find_label: fn(&str, &str) -> String,
    pub find_keys: &'static str,
    pub open_link: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub new_window: &'static str,

    // The sessions.
    pub tab_sessions: &'static str,
    pub tab_settings: &'static str,
    pub taken: &'static str,
    pub name_empty: &'static str,
    pub just_now: &'static str,
    pub minutes_ago: fn(u64) -> String,
    pub hours_ago: fn(u64) -> String,
    pub days_ago: fn(u64) -> String,
    pub new_name: &'static str,
    pub search: &'static str,
    pub end_others: fn(usize) -> String,
    pub end_all: fn(usize) -> String,
    pub end_others_hint: &'static str,
    pub new_session: &'static str,
    pub new_session_named: fn(&str) -> String,
    pub side_hint: &'static str,
    pub side_keys: &'static str,
    pub browse_bar: fn(&str) -> String,
    pub ended_bar: fn(Option<i32>) -> String,
    pub dismiss: &'static str,
    pub sure: &'static str,
    pub back: &'static str,
    pub choose: &'static str,
    pub sessions: &'static str,

    // The settings.
    pub group_text: &'static str,
    pub group_colors: &'static str,
    pub group_window: &'static str,
    pub group_prompt: &'static str,
    pub group_keys: &'static str,
    pub group_language: &'static str,
    pub group_start: &'static str,
    pub group_programs: &'static str,
    pub start_new: &'static str,
    pub start_recent: &'static str,
    pub shell_card: &'static str,
    pub shell_about: &'static str,
    pub off: &'static str,
    pub automatic: &'static str,
    pub scheme_search: &'static str,
    pub theme_search: &'static str,
    pub press_key: &'static str,
    pub value: &'static str,
    pub now: fn(&str) -> String,
    pub file: fn(&str) -> String,
    pub on_off: &'static str,
    pub keys_range: &'static str,
    pub text_range: &'static str,
    pub applies_soon: &'static str,
    pub applied_now: fn(usize) -> String,
    pub applied_next: fn(usize, &str) -> String,
    pub without: fn(usize, &str) -> String,
    pub without_hint: &'static str,
    pub that_line: &'static str,
    pub over: fn(usize) -> String,
    pub default_is: fn(&str) -> String,
    pub values: fn(&str) -> String,
    pub see_all: &'static str,
    pub previous: &'static str,
    pub next: &'static str,
    pub less: &'static str,
    pub more: &'static str,
    pub type_in: &'static str,
    pub switch: &'static str,
    pub record: &'static str,
    pub turn_off: &'static str,
    pub mend: &'static str,
    pub to_default: &'static str,
    pub file_button: &'static str,
    pub open: &'static str,
    pub default_short: &'static str,
    pub now_mark: &'static str,
    pub no_theme: &'static str,
    pub this_one: &'static str,
    pub stop: &'static str,
    pub preview: &'static str,
    pub preview_on: &'static str,
    pub preview_off: &'static str,
    pub auto_lang: &'static str,
}

/// A value of `language` in the settings' list: what it is, and words of the screens in it.
pub fn card(value: &str) -> (String, Vec<String>) {
    let (name, words) = match (value, resolve(value)) {
        ("auto", lang) => (format!("{} → {}", t().auto_lang, native(lang)), words(lang)),
        (_, lang) => (native(lang).to_owned(), words(lang)),
    };
    let sample = format!("{} · {} · {} · {} · {}", words.tab_sessions.trim(), words.tab_settings.trim(), words.copy, words.paste, words.new_window);
    (name, vec![sample])
}

fn native(lang: Lang) -> &'static str {
    match lang {
        Lang::Ko => "한국어",
        Lang::En => "English",
        Lang::Ja => "日本語",
    }
}

fn words(lang: Lang) -> &'static Words {
    match lang {
        Lang::Ko => &KO,
        Lang::En => &EN,
        Lang::Ja => &JA,
    }
}

pub static KO: Words = Words {
    new_output: "새 출력 ↓",
    picker_title: "터미널 세션",
    bell: "벨",
    find_none: "  없음",
    find_label: |q, n| format!("찾기: {q}▏{n}"),
    find_keys: "⏎ 위 · ⇧⏎ 아래 · Esc 닫기",
    open_link: "링크 열기",
    copy: "복사",
    paste: "붙여넣기",
    new_window: "새 창",

    tab_sessions: " 세션 ",
    tab_settings: " 설정 ",
    taken: "같은 이름의 세션이 있다 · 고쳐서 Enter",
    name_empty: "이름이 비었다 · 쳐서 Enter",
    just_now: "방금",
    minutes_ago: |n| format!("{n}분 전"),
    hours_ago: |n| format!("{n}시간 전"),
    days_ago: |n| format!("{n}일 전"),
    new_name: "새 이름 › ",
    search: "찾기 › ",
    end_others: |n| format!("이 창 말고 세션 {n}개를 모두 끝낸다"),
    end_all: |n| format!("세션 {n}개를 모두 끝낸다"),
    end_others_hint: " · ^D 한 번 더 · 다른 키는 그만",
    new_session: "새 세션",
    new_session_named: |n| format!("새 세션 \"{n}\""),
    side_hint: "^⇧L 찾기 · ^⇧B 숨기기",
    side_keys: "Esc 터미널로 · ^N 새로 · ^R 이름 · ^X 끝내기",
    browse_bar: |n| format!("미리보기 · {n} · Enter 전환 · Esc 돌아가기"),
    ended_bar: |c| match c {
        Some(c) => format!("끝남 (코드 {c})"),
        None => "끝남".into(),
    },
    dismiss: "치우기",
    sure: "정말? 한 번 더",
    back: "돌아가기",
    choose: "고르기",
    sessions: "세션",

    group_text: "글자",
    group_colors: "색",
    group_window: "창",
    group_prompt: "프롬프트",
    group_keys: "키",
    group_language: "언어",
    group_start: "시작",
    group_programs: "프로그램",
    start_new: "새 세션을 연다",
    start_recent: "최근에 쓴 세션을 연다(다른 창이 보는 것 말고, 없으면 새로)",
    shell_card: "bash가 스스로 만든 프롬프트 그대로(.bashrc의 PS1, starship 같은 것)",
    shell_about: "bash가 스스로 만든 프롬프트 그대로",
    off: "꺼짐",
    automatic: "(저절로)",
    scheme_search: "색 테마 찾기 › ",
    theme_search: "테마 찾기 › ",
    press_key: "누를 키를 누르기 › ",
    value: "값 › ",
    now: |v| format!("지금 {v}"),
    file: |p| format!("파일: {p}"),
    on_off: "켜짐 · 꺼짐",
    keys_range: "키 조합, 여럿이면 목록",
    text_range: "글",
    applies_soon: "바꾸면 열린 세션에도 곧 적용된다",
    applied_now: |n| format!("✓ 세션 {n}개에 바로 적용"),
    applied_next: |n, names| format!("… {n}개는 다음 프롬프트부터: {names}"),
    without: |n, names| format!("! {n}개는 셸 통합 없이 열렸다: {names}"),
    without_hint: "  그 셸에서 한 번 치면 다음 프롬프트부터 따른다:",
    that_line: "그 줄을",
    over: |n| format!("[colors]에 따로 적은 색 {n}개가 그 위에 덮는다(그 줄에서 Del이면 테마의 색)"),
    default_is: |v| format!("기본값 {v}"),
    values: |v| format!("값 {v}"),
    see_all: "모두 보며 고르기",
    previous: "앞으로",
    next: "다음으로",
    less: "줄이기",
    more: "늘리기",
    type_in: "치기",
    switch: "바꾸기",
    record: "누를 키로",
    turn_off: "끄기",
    mend: "고치기",
    to_default: "기본값으로",
    file_button: "파일",
    open: "열기",
    default_short: "기본값",
    now_mark: "● 지금",
    no_theme: "그런 테마가 없다",
    this_one: "이것으로",
    stop: "그만",
    preview: "미리보기",
    preview_on: "미리보기 켜짐 · 고르는 대로 창에 (P 끄기)",
    preview_off: "미리보기 꺼짐 · P를 누르면 고르는 대로 창에",
    auto_lang: "환경을 따른다(LC_ALL, LC_MESSAGES, LANG)",
};

pub static EN: Words = Words {
    new_output: "New output ↓",
    picker_title: "Terminal sessions",
    bell: "Bell",
    find_none: "  none",
    find_label: |q, n| format!("Find: {q}▏{n}"),
    find_keys: "⏎ up · ⇧⏎ down · Esc close",
    open_link: "Open link",
    copy: "Copy",
    paste: "Paste",
    new_window: "New window",

    tab_sessions: " Sessions ",
    tab_settings: " Settings ",
    taken: "A session has that name · mend it and Enter",
    name_empty: "The name is empty · type one and Enter",
    just_now: "just now",
    minutes_ago: |n| format!("{n} min ago"),
    hours_ago: |n| format!("{n} h ago"),
    days_ago: |n| if n == 1 { "a day ago".into() } else { format!("{n} days ago") },
    new_name: "New name › ",
    search: "Find › ",
    end_others: |n| format!("End all {n} sessions but this window's"),
    end_all: |n| format!("End all {n} sessions"),
    end_others_hint: " · ^D again · any other key stops",
    new_session: "New session",
    new_session_named: |n| format!("New session \"{n}\""),
    side_hint: "^⇧L find · ^⇧B hide",
    side_keys: "Esc to the terminal · ^N new · ^R name · ^X end",
    browse_bar: |n| format!("Preview · {n} · Enter switches · Esc goes back"),
    ended_bar: |c| match c {
        Some(c) => format!("Ended (code {c})"),
        None => "Ended".into(),
    },
    dismiss: "Clear away",
    sure: "Sure? Once more",
    back: "Back",
    choose: "choose",
    sessions: "sessions",

    group_text: "Text",
    group_colors: "Colours",
    group_window: "Window",
    group_prompt: "Prompt",
    group_keys: "Keys",
    group_language: "Language",
    group_start: "Start",
    group_programs: "Programs",
    start_new: "Open a new session",
    start_recent: "Open the session used last that no other window shows, else a new one",
    shell_card: "The prompt bash's own setup makes (.bashrc's PS1, starship and the like)",
    shell_about: "the prompt bash's own setup makes",
    off: "off",
    automatic: "(automatic)",
    scheme_search: "Find a colour theme › ",
    theme_search: "Find a theme › ",
    press_key: "Press the keys › ",
    value: "Value › ",
    now: |v| format!("now {v}"),
    file: |p| format!("File: {p}"),
    on_off: "on · off",
    keys_range: "a key combination, or a list of them",
    text_range: "text",
    applies_soon: "A change reaches the open sessions at once",
    applied_now: |n| if n == 1 { "✓ Applied to 1 session at once".into() } else { format!("✓ Applied to {n} sessions at once") },
    applied_next: |n, names| format!("… {n} at their next prompt: {names}"),
    without: |n, names| format!("! {n} opened without the shell integration: {names}"),
    without_hint: "  Typed once in that shell, it follows from the next prompt:",
    that_line: "that line",
    over: |n| format!("{n} colours set in [colors] go over it (Del on that line gives the theme's)"),
    default_is: |v| format!("Default {v}"),
    values: |v| format!("Values {v}"),
    see_all: "See them all",
    previous: "Previous",
    next: "Next",
    less: "Less",
    more: "More",
    type_in: "Type",
    switch: "Switch",
    record: "Press the keys",
    turn_off: "Turn off",
    mend: "Edit",
    to_default: "To the default",
    file_button: "File",
    open: "Open",
    default_short: "default",
    now_mark: "● now",
    no_theme: "No such theme",
    this_one: "this one",
    stop: "stop",
    preview: "preview",
    preview_on: "Preview on · the window follows the choice (P: off)",
    preview_off: "Preview off · P shows the choice on the window",
    auto_lang: "Follow the environment (LC_ALL, LC_MESSAGES, LANG)",
};

pub static JA: Words = Words {
    new_output: "新しい出力 ↓",
    picker_title: "ターミナルのセッション",
    bell: "ベル",
    find_none: "  なし",
    find_label: |q, n| format!("検索: {q}▏{n}"),
    find_keys: "⏎ 上 · ⇧⏎ 下 · Esc 閉じる",
    open_link: "リンクを開く",
    copy: "コピー",
    paste: "貼り付け",
    new_window: "新しいウィンドウ",

    tab_sessions: " セッション ",
    tab_settings: " 設定 ",
    taken: "同じ名前のセッションがある · 直して Enter",
    name_empty: "名前が空 · 入力して Enter",
    just_now: "たった今",
    minutes_ago: |n| format!("{n}分前"),
    hours_ago: |n| format!("{n}時間前"),
    days_ago: |n| format!("{n}日前"),
    new_name: "新しい名前 › ",
    search: "検索 › ",
    end_others: |n| format!("このウィンドウ以外のセッション{n}個をすべて終了する"),
    end_all: |n| format!("セッション{n}個をすべて終了する"),
    end_others_hint: " · もう一度 ^D · 他のキーでやめる",
    new_session: "新しいセッション",
    new_session_named: |n| format!("新しいセッション「{n}」"),
    side_hint: "^⇧L 検索 · ^⇧B 隠す",
    side_keys: "Esc 端末へ · ^N 新規 · ^R 名前 · ^X 終了",
    browse_bar: |n| format!("プレビュー · {n} · Enter 切替 · Esc 戻る"),
    ended_bar: |c| match c {
        Some(c) => format!("終了 (コード {c})"),
        None => "終了".into(),
    },
    dismiss: "片付ける",
    sure: "本当に? もう一度",
    back: "戻る",
    choose: "選ぶ",
    sessions: "セッション",

    group_text: "文字",
    group_colors: "色",
    group_window: "ウィンドウ",
    group_prompt: "プロンプト",
    group_keys: "キー",
    group_language: "言語",
    group_start: "起動",
    group_programs: "プログラム",
    start_new: "新しいセッションを開く",
    start_recent: "最後に使ったセッションを開く(他の窓が表示中のものを除く、なければ新規)",
    shell_card: "bash 自身の設定が作るプロンプトのまま(.bashrc の PS1、starship など)",
    shell_about: "bash 自身の設定が作るプロンプトのまま",
    off: "オフ",
    automatic: "(自動)",
    scheme_search: "色テーマを検索 › ",
    theme_search: "テーマを検索 › ",
    press_key: "キーを押す › ",
    value: "値 › ",
    now: |v| format!("現在 {v}"),
    file: |p| format!("ファイル: {p}"),
    on_off: "オン · オフ",
    keys_range: "キーの組み合わせ、複数ならリスト",
    text_range: "テキスト",
    applies_soon: "変えると開いているセッションにもすぐ反映される",
    applied_now: |n| format!("✓ セッション{n}個にすぐ反映"),
    applied_next: |n, names| format!("… {n}個は次のプロンプトから: {names}"),
    without: |n, names| format!("! {n}個はシェル統合なしで開かれた: {names}"),
    without_hint: "  そのシェルで一度入力すると次のプロンプトから従う:",
    that_line: "その行を",
    over: |n| format!("[colors] に個別に書いた色{n}個がその上に重なる(その行で Del ならテーマの色)"),
    default_is: |v| format!("既定値 {v}"),
    values: |v| format!("値 {v}"),
    see_all: "全部見て選ぶ",
    previous: "前へ",
    next: "次へ",
    less: "減らす",
    more: "増やす",
    type_in: "入力",
    switch: "切り替え",
    record: "押すキーで",
    turn_off: "オフにする",
    mend: "直す",
    to_default: "既定値に",
    file_button: "ファイル",
    open: "開く",
    default_short: "既定値",
    now_mark: "● 現在",
    no_theme: "そんなテーマはない",
    this_one: "これにする",
    stop: "やめる",
    preview: "プレビュー",
    preview_on: "プレビュー オン · 選ぶたびにウィンドウへ (P でオフ)",
    preview_off: "プレビュー オフ · P で選ぶたびにウィンドウへ",
    auto_lang: "環境に従う(LC_ALL、LC_MESSAGES、LANG)",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_picks_the_language_and_settings_override_it() {
        assert_eq!(from_env(Some("ko_KR.UTF-8")), Lang::Ko);
        assert_eq!(from_env(Some("ja_JP.UTF-8")), Lang::Ja);
        assert_eq!(from_env(Some("en_US.UTF-8")), Lang::En);
        assert_eq!(from_env(Some("C")), Lang::En);
        assert_eq!(from_env(None), Lang::En);
        assert_eq!(resolve("ja"), Lang::Ja);
        set(Lang::En);
        assert_eq!(t().copy, "Copy");
        set(Lang::Ko);
        assert_eq!(t().copy, "복사");
    }
}
