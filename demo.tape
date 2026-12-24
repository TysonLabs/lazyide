# lazyide — README demo, ~20s loop
# Record with: ./record-demo.sh (sets DEMO_DIR and a throwaway config)
Output demo.gif
Output demo.mp4

Set Shell "bash"
Set FontSize 15
Set Width 1400
Set Height 900
Set Padding 0
Set Framerate 30
Set TypingSpeed 30ms
Set PlaybackSpeed 1

# --- Hidden setup ---
Hide
Type "export TERM=xterm-256color"
Enter
Sleep 200ms
Type "clear"
Enter
Sleep 200ms
Type@1ms "./target/release/lazyide $DEMO_DIR"
Enter
Sleep 2s
# Open a file with uncommitted changes so gutter markers show
Ctrl+o
Sleep 200ms
Type@10ms "models/user.rs"
Sleep 200ms
Enter
Sleep 800ms
Show

# Start: compact layout, tree, git gutter, minimap, status bar
Sleep 1200ms

# Scroll: minimap viewport band follows
Down@25ms 50
Sleep 600ms

# Fold everything to { ... }, then unfold
Ctrl+u
Sleep 1300ms
Ctrl+u
Sleep 600ms

# Mark a diff baseline; record-demo.sh then edits the file like an agent would
Ctrl+p
Sleep 250ms
Type "mark diff"
Sleep 300ms
Enter
Sleep 2500ms

# The diff shows only what changed after the mark
Ctrl+p
Sleep 250ms
Type "git diff"
Sleep 250ms
Enter
Sleep 1300ms
Type "n"
Sleep 900ms
Enter
Sleep 600ms

# Split vertically and open a second file in the new pane
Ctrl+p
Sleep 250ms
Type "split editor vert"
Sleep 200ms
Enter
Sleep 400ms
Ctrl+p
Sleep 250ms
Type "focus other"
Sleep 200ms
Enter
Sleep 300ms
Ctrl+o
Sleep 200ms
Type "main.rs"
Sleep 200ms
Enter
Sleep 900ms
Screenshot demo.png

# Theme switch via the live-preview browser
Ctrl+p
Sleep 250ms
Type "theme"
Sleep 150ms
Enter
Sleep 300ms
Down@250ms 6
Sleep 300ms
Enter
Sleep 700ms

# Slim mode: status bar and project name go away
Ctrl+p
Sleep 250ms
Type "slim"
Sleep 250ms
Enter

# Hold final frame
Sleep 1800ms
