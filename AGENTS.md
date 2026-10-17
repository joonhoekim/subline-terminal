# AGENTS.md — subline-terminal에서 일하는 에이전트를 위한 규칙

설계의 기준은 [docs/design.md](docs/design.md)다. 결정 표기는 subline과 같다: \[확정\]/\[잠정\]/\[미결\].
\[미결\]은 임의로 정하지 않는다. 가장 단순한 동작으로 두고 `TODO(미결)`을 달거나 사람에게 묻는다.

## 개발 루프

- 작업은 태블릿에서 한다(`user@192.0.2.2:~/git/subline-terminal`). 빌드는 네이티브(aarch64), `cargo build`, `cargo test`.
- 사람을 부르는 법, 기기의 함정, 시험 습관은 subline의 `AGENTS.md`를 따른다(notify, 사람이 봐야 하는 시험의 순서).
- subline에 기대지 않는다: subline 레포의 크레이트를 쓸 수는 있지만(경로나 git 의존성), subline이 떠 있어야 도는 코드는 두지 않는다.
- 경로(`/usr/...`)나 배포판 전용 명령을 코드에 박지 않는다: XDG 변수, PATH로 찾는다.

## 작업 규칙

- 단계마다 커밋하고, 커밋 전에 staged diff를 확인한다. 원격(`origin`, GitHub 비공개)은 주인 혼자 보므로 force-push해도 된다(`--force-with-lease`).
- 코드 주석은 기본적으로 쓰지 않는다. 코드만 읽어서는 알 수 없는 제약만 한두 줄로 쓴다. 내력과 이유는 커밋 메시지에 쓴다.
- 설계와 다르게 구현해야 하면 설계 문서를 고치는 것부터 제안한다.
- 커밋 작성자는 `Joonhoe Kim <26rote@gmail.com>`.
