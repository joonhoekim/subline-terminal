#!/usr/bin/env bash
# Situations to try the terminal with, by hand: run it inside subline-terminal (or any terminal,
# to compare) and pick one. `tools/try.sh N` runs one directly; `tools/try.sh all` runs the quick
# ones in a row.

esc=$'\e'
cols() { tput cols 2>/dev/null || echo 80; }

long() { # 20 000 numbered lines at once: scrollback, flinging, the far end
    seq -f "line %05g  the quick brown fox jumps over the lazy dog  다람쥐 헌 쳇바퀴에 타고파" 1 20000
}

flood() { # as fast as it comes for 5 seconds: throughput, frames dropped, keys still answered
    # --foreground keeps yes in the terminal's process group, so Ctrl+C and Ctrl+Z reach it.
    timeout --foreground 5 yes "flood $(date +%s) ──────────────────────────────────────────── 끝까지" || true
}

stream() { # a line every 50 ms for 15 s: scroll up while it comes, the view should stay still
    for i in $(seq 1 300); do
        printf '%s stream %03d %s\n' "$(date +%T.%N | cut -c1-12)" "$i" "$(printf '%*s' $((i % 40)) '' | tr ' ' '#')"
        sleep 0.05
    done
}

burst() { # bursts of 2 000 lines with pauses: settling between frames
    for b in 1 2 3 4 5; do
        seq -f "burst $b line %g" 1 2000
        sleep 1
    done
}

colors() { # the 16, the 256 and true colour
    for i in $(seq 0 15); do printf '%s[48;5;%dm %3d %s[0m' "$esc" "$i" "$i" "$esc"; [ $((i % 8)) = 7 ] && echo; done
    for i in $(seq 16 255); do printf '%s[48;5;%dm%4d%s[0m' "$esc" "$i" "$i" "$esc"; [ $(((i - 15) % 18)) = 0 ] && echo; done
    echo
    w=$(cols)
    for row in 0 1 2; do
        for x in $(seq 0 $((w - 1))); do
            v=$((x * 255 / (w - 1)))
            case $row in 0) c="$v;0;$((255 - v))" ;; 1) c="0;$v;$((255 - v))" ;; 2) c="$v;$v;$v" ;; esac
            printf '%s[48;2;%sm %s[0m' "$esc" "$c" "$esc"
        done
        echo
    done
}

attrs() { # bold, dim, italic, underlines, inverse, strikeout, hidden
    for a in "1 bold" "2 dim" "3 italic" "4 underline" "4:3 undercurl" "21 double underline" "7 inverse" "9 strikeout" "8 hidden(→)" "1;3;4 bold italic underline"; do
        set -- $a
        printf '%-28s %s[%sm%s%s[0m\n' "$*" "$esc" "$1" "The quick 한글 fox 123" "$esc"
    done
    for c in 31 32 33 34 35 36; do printf '%s[%dm normal %s[1;%dm bold %s[0m' "$esc" "$c" "$esc" "$c" "$esc"; done
    echo
}

unicode() { # wide, combining, emoji, symbols, box drawing, right-to-left
    cat <<'EOF'
Hangul     다람쥐 헌 쳇바퀴에 타고파 · 가나다라마바사 · ㄱㄴㄷ ㅏㅑㅓ
Kana/Han   ひらがな カタカナ 漢字 中文 繁體
Combining  é → é · ñ → ñ · 한(NFD): 한 · a̐ ŏ̈
Emoji      😀 🎉 👍🏽 👨‍👩‍👧 🇰🇷 ☕️ ❤️ ✓ ✗ ⚠ ★
Symbols    → ← ↑ ↓ ⇒ ∀ ∃ ∑ ∫ √ ∞ ≠ ≤ ≥ ± × ÷ ° µ € £ ¥
Box        ┌─┬─┐ ╔═╦═╗ ╭─╮ ░▒▓█ ▁▂▃▄▅▆▇█
           │ │ │ ║ ║ ║ │ │ ▏▎▍▌▋▊▉
           ├─┼─┤ ╠═╬═╣ ╰─╯ ⠁⠃⠇⡇⣇⣧⣷⣿
           └─┴─┘ ╚═╩═╝
Powerline
RTL        שלום עולם · مرحبا بالعالم
EOF
    printf 'Escaped    é ñ å\n'
}

wrap() { # one 2 000-character line; lines that fill the row exactly and run a cell past it
    w=$(cols)
    head -c 2000 /dev/zero | tr '\0' 'x' | sed 's/x\{10\}/&·/g'
    echo
    printf '%*s|\n' $((w - 1)) "fills the row, | in the last cell"
    printf '%*s|\n' "$w" "one cell past the row, | alone below"
    # A wide character across the row's end: an a first when the width is even.
    printf '%s%s\n' "$( [ $((w % 2)) = 0 ] && printf a)" "$(printf '한%.0s' $(seq 1 $((w / 2 + 3))))"
}

progress() { # a bar redrawn in place with \r, and a spinner
    for i in $(seq 0 100); do
        w=$((i * 40 / 100))
        printf '\r[%-40s] %3d%%' "$(printf '%*s' "$w" '' | tr ' ' '=')" "$i"
        sleep 0.03
    done
    echo
    spin='⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏'
    for i in $(seq 1 60); do printf '\r%s working…' "${spin:$((i % 10)):1}"; sleep 0.05; done
    printf '\rdone          \n'
}

cursor() { # absolute moves, a scroll region, clearing, the alternate screen
    printf '%s[2J%s[H' "$esc" "$esc"
    for r in 2 4 6 8; do printf '%s[%d;%dHrow %d at column %d' "$esc" "$r" $((r * 3)) "$r" $((r * 3)); done
    printf '%s[12;1H── a scroll region of rows 12-16: ──' "$esc"
    printf '%s[12;16r' "$esc"
    for i in $(seq 1 12); do printf '%s[16;1Hregion line %d\n' "$esc" "$i"; sleep 0.1; done
    printf '%s[r%s[18;1H' "$esc" "$esc"
    echo "the alternate screen for 2 s, then back:"
    sleep 1
    printf '%s[?1049h%s[2J%s[10;10HALTERNATE SCREEN' "$esc" "$esc" "$esc"
    sleep 2
    printf '%s[?1049l' "$esc"
    echo "back on the main screen"
}

titles() { # the title, a bell, a link
    for t in "제목 하나" "title two" "세 번째 ✓"; do printf '%s]2;%s\a' "$esc" "$t"; echo "title: $t"; sleep 1; done
    printf 'bell:\a\n'
    printf 'link: %s]8;;https://github.com/joonhoekim%s\\joonhoekim on GitHub%s]8;;%s\\\n' "$esc" "$esc" "$esc" "$esc"
}

garbage() { # 64 KiB of random bytes, then a reset: nothing may hang or crash
    head -c 65536 /dev/urandom
    printf '%sc' "$esc"
    echo "survived the garbage"
}

apps() { # full-screen programs that are there
    for p in htop top less vim nvim mc; do
        command -v "$p" > /dev/null && echo "  $p"
    done
    echo "(run them by hand; q quits)"
}

items=(long flood stream burst colors attrs unicode wrap progress cursor titles garbage apps)
quick=(colors attrs unicode wrap progress cursor titles)

run() {
    [[ $1 =~ ^[0-9]+$ ]] && [ "$1" -ge 1 ] && [ "$1" -le ${#items[@]} ] || return 1
    local f=${items[$1 - 1]}
    [ -n "$f" ] || return 1
    echo "── $f ──"
    expect "$f"
    "$f"
}

expect() {
    case $1 in
        long) echo '볼 것: 위로 던지면 미끄러지다 서고, 맨 위(line 00001)를 넘겨 당기면 버티다 돌아온다' ;;
        flood) echo '볼 것: 그동안 Ctrl+C로 바로 멈추고, Ctrl+Z로 멈춘 뒤 fg로 다시 이어진다' ;;
        stream) echo '볼 것: 위로 올려 두면 보던 줄이 그대로, 아무 키나 치면 바닥으로' ;;
        burst) echo '볼 것: 몰아칠 때 끊김 없이 따라가고, 쉴 때 마지막 줄이 보인다' ;;
        colors) echo '볼 것: 색 띠가 고르고, 트루컬러 띠가 계단 없이 이어진다' ;;
        attrs) echo '볼 것: 줄마다 이름대로 그려지고, hidden 줄은 글자가 보이지 않는다' ;;
        unicode) echo '볼 것: 한글과 한자가 두 칸, 결합 문자는 한 칸, 상자는 이어진다' ;;
        wrap) echo '볼 것: 긴 줄이 다음 줄로 이어지고(골라 복사하면 한 줄로), 첫 | 는 맨 오른쪽 칸에 있고 그 뒤 빈 줄이 없으며, 둘째 | 는 다음 줄 맨 앞에 혼자, 한글 줄은 끝에 한 칸이 비고 그 글자가 다음 줄로 통째로 간다. Ctrl+Shift+G면 모두 한 줄씩' ;;
        progress) echo '볼 것: 막대가 제자리에서 차고, 스피너가 한 칸에서 돈다' ;;
        cursor) echo '볼 것: (1) row 2·4·6·8이 계단처럼 오른쪽으로 (2) region line이 12~16줄 안에서만 올라가고 위의 글은 그대로 (3) 2초 동안 화면이 비고 가운데쯤 ALTERNATE SCREEN만 (4) 돌아오면 (1)~(2)가 그대로' ;;
        titles) echo '볼 것: 창 제목이 세 번 바뀌고, 벨, 밑줄 친 링크' ;;
        garbage) echo '볼 것: 깨진 글이 쏟아진 뒤 survived the garbage, 창이 살아 있다' ;;
        apps) echo '볼 것: 목록의 앱을 직접 띄워 그려지는지, 키가 먹는지' ;;
    esac
    sleep 1.5
}

case ${1:-} in
    all) for f in "${quick[@]}"; do echo "── $f ──"; expect "$f"; "$f"; done ;;
    [0-9]*) run "$1" ;;
    *)
        for i in "${!items[@]}"; do
            printf '%2d) %-9s %s\n' $((i + 1)) "${items[$i]}" "$(grep -m1 "^${items[$i]}() {" "$0" | sed 's/.*# //')"
        done
        read -r -p "> " n
        run "$n"
        ;;
esac
