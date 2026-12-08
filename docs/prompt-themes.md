# 프롬프트 테마

[← 설계](design.md) · [셸 연동](design/shell-integration.md)

`subline-terminal prompt`가 bash의 PS1을 그리는 테마의 형식. 테마 하나가 TOML 파일 하나다: 터미널이 가진 것은 `crates/terminal/themes/NAME.toml`(`prompt.rs`의 `THEMES`에 넣는다), 자기 것은 설정 파일 옆 `themes/NAME.toml`. 설정 `prompt.theme = "NAME"`(설정 페이지에서 ←→).

## 형식

| 키 | 뜻 | 값 |
| --- | --- | --- |
| `about` | 한 줄 설명(설정 페이지와 데모에 보인다) | 글 |
| `style` | 조각을 잇는 모양 | `ribbon`(색 띠, 화살표로 이어짐), `pill`(양끝이 둥근 띠, 떨어져), `text`(색 글자, 구분자로) |
| `separator` | 조각 사이 | ribbon: 이음 글자(기본 ``), pill: 사이(기본 공백), text: 사이(기본 ` · `) |
| `begin`, `end` | ribbon의 맨 앞·맨 뒤 모양 | 글자(기본: 앞은 없음, 뒤는 이음 글자) |
| `lines` | 1: 한 줄, 2: 조각 줄 아래에 입력 줄 | 1, 2 |
| `start`, `input_start` | 첫 줄 앞, 입력 줄의 표시 글자 앞 | 글(상자 글자 등) |
| `space_before` | 프롬프트 위에 빈 줄 | true, false |
| `bold` | text 조각과 표시 글자를 굵게(기본) | true, false |
| `segments` | 조각과 그 순서 | `dir`, `git`, `status`(실패했을 때만), `duration`(2초 넘었을 때만), `time`, `session`, `host`(SSH일 때만) |
| `dir` | 폴더 줄이기 | `full`(~/git/subline-terminal/crates), `short`(가는 길의 폴더는 앞글자만: ~/g/s/crates), `base`(마지막 폴더만: crates) |
| `char` | 커서 앞 표시 | 글 |
| `[prefix]` | 조각마다 앞글자 | 예: `git = "⎇ "`, `status = "✘ "`(기본) |
| `[colors]` | 조각마다 `[글자, 바탕]`(text는 `[글자]`), `char`, `char_error`, `frame`(start·구분자) | 0–15는 팔레트의 이름 붙은 색(터미널 색을 따른다), 16–255, 또는 `"#rrggbb"` |

터미널이 직접 그리는 글자(글꼴이 없어도 칸에 맞게): powerline ``–``(화살표·꺾쇠), ``·``(반원), ``·``·``·``(삼각), 상자 그리기 U+2500–257F(둥근 모서리 포함), 블록 U+2580–259F. 다른 아이콘은 글꼴에 달렸다(Nerd Font를 전제하지 않는다).

## 비교하기

`subline-terminal prompt --demo [NAME…]`이 테마들을 같은 세 순간(git 안에서 평소, 실패하고 오래 걸림, git 밖 깊은 폴더)에 놓고 늘어놓는다. 화면으로 보려면:

```sh
THEMES=폴더 SIZE=1200x900 tools/shot.sh out.png "$(printf 'clear; subline-terminal prompt --demo\r')"
```

`tools/shot.sh`의 쓰는 법은 [테스트](testing.md#스크린샷)에 있다.
