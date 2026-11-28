# subline-terminal

창을 닫아도, 데스크톱 세션이 다시 시작되거나 로그아웃해도 셸이 살아 있는 터미널.
데몬(`subline-terminald`)이 세션을 소유하고, 터미널(`subline-terminal`)은 창 하나에 세션 하나를 그린다.
tmux의 `new -s` / `ls` / `attach -t`를 GUI로 하되, 터미널 속 터미널(창 나누기, 탭)은 두지 않는다. 배치는 창 관리자의 일이다.

[subline](https://github.com/joonhoekim/subline)과 같은 사람이 같은 감각으로 만들지만, 어느 Wayland 데스크톱에서나 쓴다.

설계는 [docs/design.md](docs/design.md). 설치와 쓰는 법은 [docs/guide.md](docs/guide.md).
