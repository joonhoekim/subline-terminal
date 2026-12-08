# 프롬프트 테마

[← 설계](design.ko.md) · [셸 연동](design/shell-integration.ko.md) · [English](prompt-themes.md)

`subline-terminal prompt`가 bash의 PS1을 그리는 테마의 형식. 테마 하나가 TOML 파일 하나다: 터미널이 가진 것은 `crates/core/themes/NAME.toml`(`crates/core/src/prompt.rs`의 `THEMES`에 넣는다), 자기 것은 설정 파일 옆 `themes/NAME.toml`. 설정 `prompt.theme = "NAME"`(설정 페이지에서 ←→로 바꾸고, Enter로 테마들을 그려 놓은 목록에서 고른다).

- 기본값 `shell`은 테마가 아니다: 터미널이 그리지 않고 bash의 프롬프트를 그대로 둔다.
- 터미널이 가진 테마와 같은 이름의 자기 테마는 읽지 않는다.
- 읽을 수 없는 테마(없는 파일, 아래 표에 없는 키, 빠진 `about`·`style`·`segments`·`char`)를 설정에 쓰면 설정은 그 값을 받지 않고 이유를 알린다.

## 형식

| 키 | 뜻 | 값 |
| --- | --- | --- |
| `about` | 한 줄 설명(설정 페이지와 데모에 보인다) | 글 |
| `style` | 조각을 잇는 모양 | `ribbon`(색 띠, 화살표로 이어짐), `pill`(양끝이 둥근 띠, 떨어져), `text`(색 글자, 구분자로) |
| `separator` | 조각 사이 | ribbon: 이음 글자(기본 ``), pill: 사이(기본 공백), text: 사이(기본 ` · `) |
| `begin`, `end` | ribbon의 맨 앞·맨 뒤 모양 | 글자(기본: 앞은 없음, 뒤는 이음 글자) |
| `lines` | 1: 한 줄, 2: 조각 줄 아래에 입력 줄 | 1(기본), 2 |
| `start`, `input_start` | 첫 줄 앞, 입력 줄의 표시 글자 앞(`input_start`는 `lines`가 2일 때만) | 글(상자 글자 등) |
| `space_before` | 프롬프트 위에 빈 줄 | true, false(기본) |
| `bold` | text 조각과 표시 글자를 굵게(기본) | true, false |
| `segments` | 조각과 그 순서 | `dir`, `git`, `status`(실패했을 때만), `duration`(2초 이상 걸렸을 때만), `time`, `session`, `host`(SSH일 때만) |
| `dir` | 폴더 줄이기 | `full`(~/git/subline-terminal/crates), `short`(기본. 가는 길의 폴더는 앞글자만, `.`으로 시작하면 두 글자: ~/g/s/crates), `base`(마지막 폴더만: crates) |
| `char` | 커서 앞 표시 | 글 |
| `[prefix]` | 조각마다 앞글자 | 예: `git = "⎇ "`, `status = "✘ "`(기본) |
| `[colors]` | 조각마다 `[글자, 바탕]`(text는 `[글자]`, 배열 없이 글자 색 하나만 써도 된다), `char`, `char_error`(실패했을 때의 표시 글자), `frame`(`start`·`input_start`·text의 구분자) | 0–15는 팔레트의 이름 붙은 색(터미널 색을 따른다), 16–255, 또는 `"#rrggbb"`. 기본: 조각은 글자 0·바탕 12, `char` 10, `char_error` 9, `frame` 8 |

조각의 글: `git`은 브랜치 이름이고(브랜치가 아니면 커밋의 앞 일곱 글자), `session`은 세션 이름, `host`는 `user@host`, `time`은 `HH:MM`, `duration`은 `3.2s`·`2m 5s`·`1h 3m`의 꼴이다. 표에 없는 조각 이름은 그리지 않는다.

터미널이 직접 그리는 글자(글꼴이 없어도 칸에 맞게): powerline ``–``(화살표·꺾쇠), ``·``(반원), ``·``·``·``(삼각), 상자 그리기 U+2500–257F(둥근 모서리 포함), 블록 U+2580–259F. 다른 아이콘은 글꼴에 달렸다(Nerd Font를 전제하지 않는다).

## 비교하기

`subline-terminal prompt --demo [NAME…]`이 테마들을 같은 세 순간(git 안에서 평소, 실패하고 오래 걸림, SSH로 들어간 git 밖 깊은 폴더)에 놓고 늘어놓는다. 이름이 없으면 `shell`을 뺀 모든 테마다. `space_before`의 빈 줄은 넣지 않고, 읽을 수 없는 테마는 그 이유를 쓴다. 화면으로 보려면:

```sh
THEMES=폴더 SIZE=1200x900 tools/shot.sh out.png "$(printf 'clear; "$SUBLINE_TERMINAL_BIN" prompt --demo\r')"
```

세션의 `SUBLINE_TERMINAL_BIN`은 데몬 옆의 `subline-terminal`, 곧 작업 트리의 빌드다. `tools/shot.sh`의 쓰는 법은 [테스트](testing.ko.md#스크린샷)에 있다.
