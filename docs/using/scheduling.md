# Run Saya on a schedule

`saya -p` and `saya start` run to the end and exit, so any scheduler can run
them: cron, launchd, systemd timers, or Windows Task Scheduler. Saya has no
scheduler of its own and writes no scheduler entries; you own the entry, and
this page gives one you can copy for each system. Flags are in [headless and
scripted use](../reference/cli-headless.md); the same defaults for CI are in
[Run Saya in CI](ci.md).

## What an unattended run must settle first

- **Nobody can answer an approval.** A scheduled run has no terminal, so the
  mode is the whole consent. `--mode read-only` (the `-p` default) is for
  reports. `--mode accept-edits --write <path>` lets the job edit that path and
  nothing else. `--mode bypass` runs host commands as you with no question and
  is not a good default for anything scheduled. See [approvals and
  modes](approvals-and-modes.md).
- **Shell access depends on the platform.** With nobody to approve, a command
  runs only in the sandbox (network-less, writes confined to the folder),
  unless an `--allow-command` rule or `bypass` sends it to the host.
  macOS and Linux have one; Windows does not (see [What Saya contains on
  Windows](../capabilities/files-and-shell.md#what-saya-contains-on-windows)).
  On Linux, `read-only` has no shell at all, because the Linux sandbox cannot
  make the folder write-denied; `accept-edits` does. Read the platform notes
  in [files and shell](../capabilities/files-and-shell.md) before relying on a
  command in a scheduled job.
- **A key is a secret reference, never a literal in the entry.** Schedulers
  start with a nearly empty environment and store their entries where other
  tools and backups can read them.
- **One job per folder.** A second job over a folder a live job holds is
  refused, so an overlapping run does not corrupt the first. Give each run its
  own `--job-id`; an id already in use is refused.
- **Set ceilings.** `--max-turns`, `--max-budget-usd` and
  `--coding-max-elapsed-seconds` end a runaway job; also set the scheduler's
  own time limit.

## Getting the key to the job

Pick one; none puts the key in the scheduler entry.

1. **A key file named by the config.** In your Saya config:

   ```toml
   [ai]
   api_key = { file = "/home/you/.config/saya-schedule/api-key" }
   ```

   The path is literal: `~` and `$VARS` are not expanded. Make the file
   readable by you alone (`chmod 600` on Unix; on Windows `icacls <file>
   /inheritance:r /grant:r "${env:USERNAME}:(R)"`). On Windows write the path
   as a TOML literal string, `{ file = 'C:\Users\you\saya\api-key' }`.
2. **The keyring.** `saya config key set <name>` stores the key and
   `api_key = { keyring = "<name>" }` reads it: Keychain on macOS, Credential
   Manager on Windows, the kernel keyring on Linux. The Linux keyring is
   memory only and does not survive a reboot, so it does not suit a timer. If
   the store is unavailable to the scheduled process the reference fails; Saya
   never falls back to another source.
3. **An environment file that the wrapper loads.** Keep the default
   `api_key = { env = "SAYA_API_KEY" }` and have the wrapper below read
   `SAYA_API_KEY=...` from a `0600` file outside the repository. A project
   file such as `.env` is never loaded implicitly.

`saya config doctor` reports whether a reference resolves without printing the
value; run it once as the scheduled user before the first scheduled run.

## The wrapper script

Put the logic in one script so every scheduler runs the same thing. Cron
treats `%` specially and launchd and systemd quote differently, so a script is
less error-prone than a long command in the entry. This one reads a report,
writes the JSON result and stderr to files, and passes the exit code on.

`/home/you/bin/saya-nightly.sh` (Unix; `chmod 700`):

```sh
#!/bin/sh
set -u
project="$HOME/work/project"
state="$HOME/.local/state/saya-schedule"
envfile="$HOME/.config/saya-schedule/env"   # optional: SAYA_API_KEY=...

# A scheduler starts with a minimal PATH: name the binary in full.
saya="$HOME/.local/bin/saya"

if [ -r "$envfile" ]; then set -a; . "$envfile"; set +a; fi
mkdir -p "$state" || exit 2
cd "$project" || exit 2

id="nightly-$(date +%Y%m%dT%H%M%S)"
printf '%s' "Summarise what changed in the last 24 hours. Do not modify files." |
  "$saya" --non-interactive --mode read-only --format json \
    -p - --job-id "$id" \
    --max-turns 20 --max-budget-usd 1 --coding-max-elapsed-seconds 900 \
    >"$state/$id.json" 2>"$state/$id.err"
code=$?

if [ "$code" -ne 0 ]; then
  echo "saya job $id exited $code; see $state/$id.err" >&2
fi
exit "$code"
```

`-p -` reads the task from stdin (at most 16 KiB), which avoids quoting a long
task in each scheduler. Result files accumulate in `$state`; remove old ones
with your own housekeeping.

To let the job edit, change the mode and state the scope, keeping it to the
folder the job should touch:

```sh
"$saya" --non-interactive --mode accept-edits --format json \
  -p - --job-id "$id" --write reports/ ...
```

To start a job with `saya start` instead, which gives a durable job you can
list, review and rewind, replace the `saya` line with the following. It takes
a job id and a task, and `--approve` answers the approve question that nobody
is there to answer. The id must be new on every run. `--managed` works in a
separate checkout rather than your folder; its changes reach the folder only
when you apply them with `saya job apply`. A folder that cannot have a checkout
(an unborn index, a sparse clone, a nested repository) starts in place instead
and says so on stderr, so check that line if in-place edits would matter.

```sh
"$saya" --non-interactive --mode accept-edits --format json \
  start "$id" "Update the changelog from merged pull requests" \
  --write CHANGELOG.md --approve --managed \
  >"$state/$id.json" 2>"$state/$id.err"
```

## Exit codes to alert on

`saya -p` ends with exactly one of these; anything but `0` deserves an alert:

| code | meaning | usual action |
| --- | --- | --- |
| `0` | completed | read `result` in the JSON file |
| `2` | usage or consent refusal; nothing started | fix the entry or the flags |
| `5` | failed, including a turn or budget limit | read `.err` and the JSON `subtype` |
| `6` | paused by a guard; resumable | `saya -p "continue" --resume <id>`, or inspect |
| `7` | the answer did not match `--json-schema` | fix the schema or retry |
| `130` | cancelled | find out who stopped it |

`saya start` exits `5` when the command itself errors and `0` otherwise, so do
not alert on its exit code alone: read `outcome.state` in the JSON and treat
anything but `completed` as a problem.

```sh
jq -e '.outcome.state == "completed"' "$state/$id.json"
```

`saya job show <id>` and `saya job events <id>` read the durable record of any
run, whichever scheduler started it. Sessions are kept in
`SAYA_SESSION_DIR` when set, otherwise `$XDG_DATA_HOME/saya/sessions`,
`~/.local/share/saya/sessions` or `%APPDATA%\saya\sessions`; local state is in
`saya/state.sqlite3` under the platform data directory.

## cron

```cron
# m  h  dom mon dow   command
30  6  *   *   1-5   /home/you/bin/saya-nightly.sh >>/home/you/.local/state/saya-schedule/cron.log 2>&1
```

Install it with `crontab -e`. cron runs with `HOME` set but a minimal `PATH`,
which is why the wrapper names the binary in full. Set `MAILTO=you@example.com`
at the top of the crontab to receive the script's stderr when it reports a
failure. A run missed while the machine was off is not made up.

## launchd (macOS)

`~/Library/LaunchAgents/dev.example.saya-nightly.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.example.saya-nightly</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/sh</string>
    <string>/Users/you/bin/saya-nightly.sh</string>
  </array>
  <key>StartCalendarInterval</key>
  <dict>
    <key>Hour</key><integer>6</integer>
    <key>Minute</key><integer>30</integer>
  </dict>
  <key>StandardOutPath</key>
  <string>/Users/you/Library/Logs/saya-nightly.out.log</string>
  <key>StandardErrorPath</key>
  <string>/Users/you/Library/Logs/saya-nightly.err.log</string>
</dict>
</plist>
```

Replace `dev.example` and `/Users/you` with your own. Load, run once, check and
remove it:

```sh
launchctl bootstrap "gui/$(id -u)" ~/Library/LaunchAgents/dev.example.saya-nightly.plist
launchctl kickstart -k "gui/$(id -u)/dev.example.saya-nightly"
launchctl print "gui/$(id -u)/dev.example.saya-nightly" | grep -i "last exit"
launchctl bootout "gui/$(id -u)/dev.example.saya-nightly"
```

A LaunchAgent runs in your login session, so the Keychain is available once
you are logged in. If the Mac is asleep at the scheduled time, launchd runs the
job on the next wake. This entry runs every day; to narrow it, give
`StartCalendarInterval` an array of dictionaries, one per weekday, each with a
`Weekday` key (1 is Monday) beside `Hour` and `Minute`.

## systemd timers (Linux)

`~/.config/systemd/user/saya-nightly.service`:

```ini
[Unit]
Description=Saya nightly report

[Service]
Type=oneshot
WorkingDirectory=%h/work/project
ExecStart=%h/bin/saya-nightly.sh
TimeoutStartSec=20min
```

`~/.config/systemd/user/saya-nightly.timer`:

```ini
[Unit]
Description=Run the Saya nightly report

[Timer]
OnCalendar=Mon..Fri 06:30
Persistent=true

[Install]
WantedBy=timers.target
```

```sh
systemctl --user daemon-reload
systemctl --user enable --now saya-nightly.timer
systemctl --user list-timers saya-nightly.timer
systemctl --user start saya-nightly.service      # run it once now
journalctl --user -u saya-nightly.service        # stdout and stderr
systemctl --user --failed                        # a non-zero exit shows here
```

A non-zero exit from the wrapper marks the unit failed; add
`OnFailure=` to the service to start your own alerting unit.
`Persistent=true` runs a missed activation when the machine next starts. To
run while you are logged out, enable lingering once:
`loginctl enable-linger "$USER"`.

## Windows Task Scheduler

Windows has no sandbox for commands, so on a schedule use `--mode read-only`,
or `accept-edits` with a narrow `--write`; with no `--allow-command` rule
neither runs a host command (see
[What Saya contains on Windows](../capabilities/files-and-shell.md#what-saya-contains-on-windows)).

`C:\Users\you\bin\saya-nightly.ps1`:

```powershell
$ErrorActionPreference = 'Stop'
$project = Join-Path $env:USERPROFILE 'work\project'
$state   = Join-Path $env:LOCALAPPDATA 'saya-schedule'
$saya    = Join-Path $env:LOCALAPPDATA 'Programs\saya\saya.exe'
New-Item -ItemType Directory -Force -Path $state | Out-Null

$id   = 'nightly-' + (Get-Date -Format 'yyyyMMddTHHmmss')
$task = Join-Path $state "$id.task.txt"
Set-Content -Path $task -Encoding ascii -Value 'Summarise what changed in the last 24 hours. Do not modify files.'

# Optional: SAYA_API_KEY=... lines in an owner-only file outside the repository.
$envfile = Join-Path $env:USERPROFILE '.config\saya-schedule\env'
if (Test-Path $envfile) {
  Get-Content $envfile | ForEach-Object {
    $name, $value = $_ -split '=', 2
    if ($name) { Set-Item -Path "Env:$name" -Value $value }
  }
}

$p = Start-Process -FilePath $saya -WorkingDirectory $project -NoNewWindow -Wait -PassThru `
  -ArgumentList @('--non-interactive', '--mode', 'read-only', '--format', 'json', '-p', '-',
                  '--job-id', $id, '--max-turns', '20', '--max-budget-usd', '1',
                  '--coding-max-elapsed-seconds', '900') `
  -RedirectStandardInput $task `
  -RedirectStandardOutput (Join-Path $state "$id.json") `
  -RedirectStandardError  (Join-Path $state "$id.err")
Remove-Item $task
if ($p.ExitCode -ne 0) { [Console]::Error.WriteLine("saya job $id exited $($p.ExitCode)") }
exit $p.ExitCode
```

Register it from a command prompt or PowerShell with `schtasks`:

```bat
schtasks /Create /TN "SayaNightly" /SC WEEKLY /D MON,TUE,WED,THU,FRI /ST 06:30 ^
  /TR "powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File C:\Users\you\bin\saya-nightly.ps1"
schtasks /Run /TN "SayaNightly"
schtasks /Query /TN "SayaNightly" /V /FO LIST
schtasks /Delete /TN "SayaNightly" /F
```

or with the PowerShell cmdlets, which also set a time limit and run a missed
activation when the machine next starts:

```powershell
$action   = New-ScheduledTaskAction -Execute 'powershell.exe' `
  -Argument '-NoProfile -ExecutionPolicy RemoteSigned -File C:\Users\you\bin\saya-nightly.ps1'
$trigger  = New-ScheduledTaskTrigger -Weekly -DaysOfWeek Monday,Tuesday,Wednesday,Thursday,Friday -At 6:30am
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -ExecutionTimeLimit (New-TimeSpan -Minutes 20)
Register-ScheduledTask -TaskName 'SayaNightly' -Action $action -Trigger $trigger -Settings $settings
```

`Query` shows `Last Result`: the script's exit code, `0` for success. The task
runs as you, only while you are logged on, unless you register it with a stored
password; Credential Manager entries and your user-level key file belong to
that same account. The result and error files are in `%LOCALAPPDATA%\saya-schedule`.
