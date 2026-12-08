// The two languages of the site, and the words of the site's own frame (header, footer,
// navigation, buttons) in each. A page's frame is in the language of its document. Nothing
// here reads the file system, so client components import it too.

export type Lang = "en" | "ko";

export const LANGS: Lang[] = ["en", "ko"];

export function otherLang(lang: Lang): Lang {
  return lang === "en" ? "ko" : "en";
}

/** A language's own name, as the switch to it and the mark on a document in it show it. */
export const LANG_NAME: Record<Lang, string> = { en: "English", ko: "한국어" };

export interface Strings {
  description: string;
  skip: string;
  mainNav: string;
  install: string;
  guide: string;
  design: string;
  /** label of the link to the same page in this language, read by a screen reader */
  switchTo: string;
  documents: string;
  documentsMenu: string;
  allDocuments: string;
  onThisPage: string;
  onThisPageInline: string;
  pager: string;
  previous: string;
  next: string;
  viewSource: string;
  notices: string;
  thirdParty: string;
  footnotes: string;
  permalink: (heading: string) => string;
  table: string;
  /** shown, in this language, on a document that has no page in this language */
  onlyByRule: (language: string) => string;
  onlyForNow: (language: string) => string;
  theme: { system: string; light: string; dark: string };
  themeTitle: (current: string) => string;
  themeLabel: (current: string, next: string) => string;
  /** group names of the navigation that are not read from the design map */
  groups: Record<"use" | "design" | "design-unmapped" | "dev" | "more" | "repo", string>;
}

export const STRINGS: Record<Lang, Strings> = {
  en: {
    description:
      "subline-terminal is a terminal emulator for Linux (Wayland), macOS and Windows, written in Rust. A daemon owns " +
      "the sessions and a window only shows them, so a shell keeps running when its window is closed or the desktop " +
      "session restarts.",
    skip: "Skip to content",
    mainNav: "Main",
    install: "Install",
    guide: "Guide",
    design: "Design",
    switchTo: "This page in English",
    documents: "Documents",
    documentsMenu: "Documents (menu)",
    allDocuments: "All documents",
    onThisPage: "On this page",
    onThisPageInline: "On this page (inline)",
    pager: "Previous and next page",
    previous: "Previous",
    next: "Next",
    viewSource: "View this page's Markdown on GitHub",
    notices: "License and notices",
    thirdParty: "Third-party licenses",
    footnotes: "Notes",
    permalink: (heading) => `Permalink to “${heading}”`,
    table: "Table (scrolls sideways)",
    onlyByRule: (language) => `This document is in ${language} only.`,
    onlyForNow: (language) => `This document is in ${language} only for now.`,
    theme: { system: "System", light: "Light", dark: "Dark" },
    themeTitle: (current) => `Theme: ${current}`,
    themeLabel: (current, next) => `Color theme: ${current}. Switch to ${next}.`,
    groups: {
      use: "Use",
      design: "Design",
      "design-unmapped": "Design: not in the map",
      dev: "Development",
      more: "Other documents",
      repo: "Repository",
    },
  },
  ko: {
    description:
      "subline-terminal은 Linux(Wayland), macOS, Windows에서 도는 터미널 에뮬레이터다. Rust로 만든다. 데몬이 세션을 " +
      "소유하고 창은 세션을 보이기만 하므로, 창을 닫거나 데스크톱 세션이 다시 시작돼도 셸은 계속 돈다.",
    skip: "본문으로 건너뛰기",
    mainNav: "주 메뉴",
    install: "설치",
    guide: "사용 안내",
    design: "설계",
    switchTo: "이 페이지를 한국어로",
    documents: "문서",
    documentsMenu: "문서(메뉴)",
    allDocuments: "모든 문서",
    onThisPage: "이 페이지에서",
    onThisPageInline: "이 페이지에서(본문 안)",
    pager: "이전 페이지와 다음 페이지",
    previous: "이전",
    next: "다음",
    viewSource: "이 페이지의 Markdown을 GitHub에서 보기",
    notices: "라이선스와 고지",
    thirdParty: "서드파티 라이선스",
    footnotes: "주",
    permalink: (heading) => `“${heading}”의 링크`,
    table: "표(옆으로 스크롤된다)",
    onlyByRule: (language) => `이 문서는 ${language}로만 있다.`,
    onlyForNow: (language) => `이 문서는 아직 ${language}로만 있다.`,
    theme: { system: "시스템", light: "밝게", dark: "어둡게" },
    themeTitle: (current) => `테마: ${current}`,
    themeLabel: (current, next) => `색 테마: ${current}. 누르면 ${next}.`,
    groups: {
      use: "사용",
      design: "설계",
      "design-unmapped": "설계: 지도에 없는 문서",
      dev: "개발",
      more: "그 밖의 문서",
      repo: "레포",
    },
  },
};

/** A language's name inside a sentence of the other language. */
export const LANG_NAME_IN: Record<Lang, Record<Lang, string>> = {
  en: { en: "English", ko: "Korean" },
  ko: { en: "영어", ko: "한국어" },
};
