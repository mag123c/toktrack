#!/usr/bin/env bash
# Test the same archive layout that release.yml publishes, with isolated local usage.
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
platform=$(node -p "process.platform + '-' + process.arch")
ext=''
if [[ "$platform" == win32-* ]]; then ext=.exe; fi
mkdir -p "$work/package" "$work/install" "$work/home/.claude/projects/example"
cp -R npm/{bin,package.json,recap} "$work/package/"
cp "target/debug/toktrack$ext" "$work/package/bin/toktrack-$platform$ext"
cd "$work/package"
archive=$(npm pack --silent --ignore-scripts)
cd "$work/install"
npm install --no-audit --no-fund --ignore-scripts --offline "../package/$archive"
export HOME="$work/home"
export USERPROFILE="$HOME"
export CLAUDE_CONFIG_DIR="$HOME/.claude"
if [[ "$platform" == win32-* ]]; then
  export USERPROFILE="$(cygpath -w "$HOME")"
  export CLAUDE_CONFIG_DIR="$(cygpath -w "$HOME/.claude")"
fi
cat > "$HOME/.claude/projects/example/session.jsonl" <<'JSON'
{"type":"assistant","timestamp":"2024-01-13T12:34:56Z","sessionId":"private-session","requestId":"request01","cwd":"/private-project","message":{"id":"message01","model":"claude-sonnet-4-20250514","usage":{"input_tokens":21,"output_tokens":5,"cache_creation_input_tokens":3,"cache_read_input_tokens":71}}}
JSON
run=(npx --no-install toktrack)
"${run[@]}" recap --year 2024 --json > recap.json
node <<'JS'
const assert = require('node:assert/strict');
const data = require('./recap.json');
assert.deepEqual(data.tools, [{ id: 'claude-code', tokens: 100 }]);
assert(!JSON.stringify(data).includes('private-'));
// The share module loads lazily and would otherwise go untested on non-interactive CI.
const { createShareText } = require('./node_modules/toktrack/recap/share.cjs');
const post = createShareText(data);
assert.match(post, /Claude Code 100%/);
assert.match(post, /npx toktrack@latest recap/);
JS
test ! -d "$HOME/.toktrack/recap"
if "${run[@]}" recap --year 2024 --json --hide-cost; then echo "Unexpected cost-bearing JSON"; exit 1; fi
out='my recap.mp4'
# Even an inherited renderer flag must not leak share text into a pipeline.
TOKTRACK_RECAP_SHARE=1 "${run[@]}" recap --year 2024 --hide-cost -o "$out" > recap.stdout
test ! -s recap.stdout
test -s "$out"
ffmpeg=$(find "$HOME/.toktrack/recap" -type f -name "ffmpeg$ext" -print -quit)
# Detect short output even if both streams are present. Allow a single AAC frame of padding.
pixels=$("$ffmpeg" -v error -xerror -i "$out" -map 0:v:0 -vf scale=2:2 -pix_fmt gray -f rawvideo - | wc -c)
pcm=$("$ffmpeg" -v error -xerror -i "$out" -map 0:a:0 -ac 2 -ar 48000 -f s16le - | wc -c)
(( pixels == 450 * 4 ))
(( pcm >= (15 * 48000 - 1024) * 4 && pcm <= (15 * 48000 + 1024) * 4 ))
if "${run[@]}" recap --year 2024 -o "$out"; then echo "Unexpected overwrite"; exit 1; fi
test -s "$out"
echo "Packed recap passed for $platform"
