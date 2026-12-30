# Charm VHS tape for Konvert CLI demo
# Record locally with: vhs docs/media/demo.tape

Output docs/media/cli_demo.webp

Require konvert

Set Shell "bash"
Set FontFamily "JetBrains Mono"
Set FontSize 24
Set Width 1920
Set Height 1080
Set Framerate 60
Set Padding 32
Set BorderRadius 12
Set Theme "Breeze"
Set TypingSpeed 65ms

Hide
Type "rm -rf /tmp/konvert-vhs && mkdir -p /tmp/konvert-vhs && cd /tmp/konvert-vhs"
Enter
Type "magick -size 1920x1080 gradient:#1a1a2e-#3daee9 photo.png"
Enter
Type "ffmpeg -y -f lavfi -i testsrc=duration=2:size=1280x720:rate=30 -c:v libx264 -pix_fmt yuv420p clip.mp4 >/dev/null 2>&1"
Enter
Type "printf '1\n00:00:00,000 --> 00:00:02,000\nHello from Konvert!\n' > subs.srt"
Enter
Type "export PS1='\[\e[36m\]~/media\[\e[0m\] $ '"
Enter
Type "clear"
Enter
Sleep 500ms
Show
Sleep 600ms

Type "konvert --doctor"
Sleep 400ms
Enter
Sleep 3s

Type "konvert -t webp -q 85 photo.png"
Sleep 400ms
Enter
Sleep 2.5s

Type "konvert -t txt subs.srt"
Sleep 400ms
Enter
Sleep 2s

Type "konvert -t discord_20mb clip.mp4"
Sleep 400ms
Enter
Sleep 4s
