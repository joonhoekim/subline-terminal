# 에이전트에게 제공하는 것

[← 설계](../design.ko.md) · [English](agents.md)

세션에서 도는 에이전트는 모든 프로그램이 쓰는 명령을 쓴다([세션의 상태](status.ko.md), [프로그램이 옆에 띄우기](beside.ko.md)). 이 문서는 에이전트가 그 명령을 어떻게 배우는지, 그리고 한 에이전트만을 위해 만든 것이 무엇인지 적는다.

## skill

- 레포의 `skills/subline-terminal/SKILL.md`는 Agent Skills 형식의 skill이다: skill의 이름을 가진 폴더에, frontmatter(`name`, `description`)로 시작하고 Markdown이 이어지는 `SKILL.md`가 있다.
- 이 형식을 읽는 에이전트는 `description`을 컨텍스트에 두고, 나머지는 일에 필요할 때 읽는다. 그래서 description은 skill이 언제 쓰이는지를 적는다: 환경에 `SUBLINE_TERMINAL_ID`가 있을 때, 사용자가 세션, pane, 사이드바를 말할 때, 세션 밖의 에이전트가 사용자가 열어 볼 수 있는 세션에 프로그램을 띄울 때, 사용자가 여러 에이전트(멤버, 워커, 오케스트레이션)를 보이게 두라고 할 때.
- skill에는 usage만으로는 에이전트가 알 수 없는 것이 있다:
  - 세션 안에서 도는지 아는 방법과, 세션 밖에서 명령들이 하는 일
  - 세션 밖에서 부르는 에이전트의 규칙: 세션의 이름 앞에 작업 단위의 이름을 붙이고, 작업 단위의 세션을 창 하나에 `--beside --of`로, 사이드바에서 한 세션 아래에 `--parent`로 모으고, 띄운 세션은 끝내고 남긴 세션은 알린다([Orca와 함께 쓰기](orca.ko.md#skill))
  - 언제 어떤 상태를 알릴지(사용자 없이는 더 진행할 수 없을 때 `waiting`)
  - `peers`가 같은 트리에서 일하는 다른 세션을 보인다는 것과, 상태를 알려야 세션이 거기에 보인다는 것
  - 어떤 일에 어떤 명령이 맞는지: 사용자가 봐야 하는 것은 `run --beside`, 백그라운드는 `run -d`, 셸의 한 줄은 `exec`, 프롬프트에 있지 않은 프로그램은 `send`와 `wait`
  - 다른 에이전트를 멤버로 옆 pane에 두는 법: 지시문, 세션 이름을 에이전트 쪽 이름과 맞추기, 다음 일을 주기(대화를 비우는 두 방법), 세션 사이의 메시지 앞에 보내는 이름을 붙이는 약속, 멤버마다 git worktree를 주는 예, 이름 짓기, 그 밖의 사례. 멤버는 사용자가 원하는 동안 끝내지 않고 다시 쓴다
  - 규칙: 제가 시작하지 않은 세션에 입력하거나 그 세션을 끝내지 않고, 화면을 읽기보다 exit code를 쓴다
  - exit code
- skill은 동작을 더하지 않는다. 적힌 것은 모두 명령이므로, skill 없이 `subline-terminal help`를 읽는 에이전트도 같은 일을 할 수 있다.
- skill은 셸에서 명령을 실행하는 에이전트면 쓴다. 특정 에이전트나 앱만을 위해 쓰는 것은 권장하지 않는다.
  - 한 에이전트로 쓴 예는 적을 수 있다. 그때는 어느 에이전트의 예인지 밝히고, 다른 에이전트는 제 것으로 바꿔 쓴다고 적는다. 여러 에이전트를 멤버로 두는 사례가 그렇다: 세션 이름을 주는 플래그, 대화를 비우는 명령, 권한 모드는 에이전트마다 다르고, 구체적인 줄이 있어야 쓸 수 있다.
- skill은 파일 하나다. 형식은 `SKILL.md` 옆에 스크립트와 참고 파일을 둘 수 있게 하지만 skill에는 필요 없다: 실행할 것이 프로그램 자체다.
- skill은 영어만 있다. 프로그램의 글처럼 에이전트가 읽는 글이고, 문서가 아니다.

## 전달

- 파일은 바이너리에 들어 있다. 출력되는 skill은 설치된 버전의 것이므로, 거기 적힌 명령은 그 바이너리에 있는 명령이다.
- `subline-terminal skill`은 그것을 출력한다.
- `subline-terminal skill install DIR`은 `DIR/subline-terminal/SKILL.md`를 쓰고 그 경로를 출력한다. 형식이 요구하는 대로 폴더 이름이 skill의 이름이다.
- 프로그램은 어느 에이전트의 폴더도 모른다: DIR을 받는다. 에이전트가 읽는 폴더는 에이전트에 따라 바뀌고, 프로그램 안의 목록은 다음 버전까지 틀린 채로 남는다. 폴더는 [사용 안내](../guide.ko.md#에이전트용-skill)에 있다.
- `DIR/subline-terminal`에 있는 것에 따라 쓸지가 정해진다:

  | 있는 것 | 하는 일 |
  | --- | --- |
  | 아무것도 없거나 빈 폴더 | skill을 쓴다 |
  | `name`이 `subline-terminal`인 `SKILL.md` | 바꿔 쓴다: 이 skill의 이전 사본이다 |
  | 다른 이름의 `SKILL.md`, `SKILL.md` 없이 무언가 든 폴더, 파일 | 그대로 두고 오류로 끝난다 |

- 설치 스크립트는 skill을 설치하지 않는다. 사용자가 어떤 에이전트를 쓰는지 모른다.

## 명령과 맞추기

skill은 명령에 대한 글이므로 테스트가 읽는다([테스트](../testing.ko.md#skill)).

- 거기 있는 명령 줄은 모두 usage에 있는 명령을, 그 명령에 있는 옵션으로 부른다.
- frontmatter는 형식의 규칙을 지킨다: `name`은 폴더의 이름이고 소문자, 숫자, 하이픈으로 되어 있으며, `description`은 있고 1024자 안이며, 형식에 없는 필드는 없다.

## 한 에이전트를 위한 것

- `subline-terminal hook claude`는 Claude Code의 hook 이벤트로 상태를 알린다([세션의 상태](status.ko.md#claude-code-hook)). hook은 이벤트마다 실행되고, skill은 에이전트가 고를 때 읽힌다. 그래서 상태는 skill보다 hook이 더 확실하게 알리고, skill은 hook이 하지 않는 것을 맡는다.
- `subline-terminal claude`는 Claude Code agent teams의 teammate를 pane에 띄운다([tmux 호환](tmux.ko.md)).
