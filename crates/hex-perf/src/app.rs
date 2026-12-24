//! Starts the selftest build off-screen (never activated) with its own data copy, and measures the app's process tree (Windows counters).
use crate::cdp::Res;
use serde_json::Value;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

pub struct App {
    child: Child,
    pub pid: u32,
    pub started: Instant,
}

pub struct Launch<'a> {
    pub exe: &'a Path,
    pub data: &'a Path,
    pub port: u16,
    pub window: (u32, u32),
    /// keep the "never throttle hidden / occluded windows" switches (frame pacing runs); off for the hidden-window idle test
    pub no_throttle: bool,
    /// start with the tray behaviour (HEX_TRAY): closing the window hides it
    pub tray: bool,
    /// a real window on the main screen: only there the app moves its window and rests its page
    pub on_screen: bool,
}

pub fn free_port() -> Res<u16> {
    let l = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(l.local_addr()?.port())
}

impl App {
    pub fn start(l: &Launch) -> Res<App> {
        let mut args = format!("--remote-debugging-port={} --remote-allow-origins=*", l.port);
        if l.no_throttle {
            args.push_str(" --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding");
        }
        let started = Instant::now();
        let child = Command::new(l.exe)
            .env("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", args)
            .env("HEX_DATA", l.data)
            .env("HEX_DRY_RUN", "1")
            .env("HEX_NO_ACCOUNTS", "1")
            .env("HEX_NO_ART", "1")
            .env("HEX_NO_UPDATE", "1")
            .env("HEX_NO_SHOP", "1")
            .env("HEX_WINDOW", format!("{}x{}", l.window.0, l.window.1))
            .env_remove("HEX_OFFSCREEN")
            .envs((!l.on_screen).then_some(("HEX_OFFSCREEN", "1")))
            .env_remove("HEX_ROUTE")
            .envs(l.tray.then_some(("HEX_TRAY", "1")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {}: {e}", l.exe.display()))?;
        let pid = child.id();
        Ok(App { child, pid, started })
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Stops only the process this run started (children of the WebView2 runtime exit with it).
    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.stop();
    }
}

const PS: &str = r"
$ErrorActionPreference='SilentlyContinue'
$root=[int]$args[0]
$all=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine,WorkingSetSize,KernelModeTime,UserModeTime)
$set=@{}; $set[$root]=1
do { $n=0; foreach($p in $all){ if($set.ContainsKey([int]$p.ParentProcessId) -and -not $set.ContainsKey([int]$p.ProcessId)){ $set[[int]$p.ProcessId]=1; $n++ } } } while($n -gt 0)
$priv=@{}; foreach($g in (Get-Process | Where-Object { $set.ContainsKey($_.Id) })){ $priv[$g.Id]=[int64]$g.PrivateMemorySize64 }
$procs=@(); foreach($p in $all){ if($set.ContainsKey([int]$p.ProcessId)){
  $ty='browser'; if($p.CommandLine -match '--type=([\w-]+)'){ $ty=$Matches[1] }
  if($p.ProcessId -eq $root){ $ty='app' }
  $procs += [pscustomobject]@{pid=[int]$p.ProcessId;name=$p.Name;type=$ty;ws=[int64]$p.WorkingSetSize;priv=[int64]$priv[[int]$p.ProcessId];cpu=([int64]$p.KernelModeTime+[int64]$p.UserModeTime)} } }
$ded=0;$sh=0;$util=0
try { foreach($s in (Get-Counter '\GPU Process Memory(*)\Dedicated Usage','\GPU Process Memory(*)\Shared Usage','\GPU Engine(*)\Utilization Percentage' -ErrorAction Stop).CounterSamples){
  if($s.InstanceName -match 'pid_(\d+)_'){ if($set.ContainsKey([int]$Matches[1])){
    if($s.Path -like '*dedicated usage'){ $ded+=$s.CookedValue } elseif($s.Path -like '*shared usage'){ $sh+=$s.CookedValue } else { $util+=$s.CookedValue } } } } } catch {}
[pscustomobject]@{procs=$procs;gpuDedicated=$ded;gpuShared=$sh;gpuUtil=$util} | ConvertTo-Json -Depth 4 -Compress
";

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub at: Option<Instant>,
    pub rss_mb: f64,
    pub private_mb: f64,
    pub browser_mb: f64,
    pub renderer_mb: f64,
    pub gpu_proc_mb: f64,
    pub procs: usize,
    pub cpu_100ns: i64,
    pub gpu_dedicated_mb: f64,
    pub gpu_shared_mb: f64,
    pub gpu_util: f64,
}

pub fn sample(pid: u32) -> Res<Sample> {
    let out =
        Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &format!("& {{ {PS} }} {pid}")]).stderr(Stdio::null()).output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("process sample: {e}: {text}"))?;
    let mb = |b: i64| b as f64 / 1048576.0;
    let mut s = Sample {
        at: Some(Instant::now()),
        gpu_dedicated_mb: v["gpuDedicated"].as_f64().unwrap_or(0.0) / 1048576.0,
        gpu_shared_mb: v["gpuShared"].as_f64().unwrap_or(0.0) / 1048576.0,
        gpu_util: v["gpuUtil"].as_f64().unwrap_or(0.0),
        ..Default::default()
    };
    let list: Vec<Value> = match &v["procs"] {
        Value::Array(a) => a.clone(),
        Value::Null => vec![],
        o => vec![o.clone()],
    };
    for p in &list {
        let (ws, pr) = (p["ws"].as_i64().unwrap_or(0), p["priv"].as_i64().unwrap_or(0));
        s.rss_mb += mb(ws);
        s.private_mb += mb(pr);
        s.cpu_100ns += p["cpu"].as_i64().unwrap_or(0);
        match p["type"].as_str().unwrap_or("") {
            "app" | "browser" => s.browser_mb += mb(ws),
            "renderer" => s.renderer_mb += mb(ws),
            "gpu-process" => s.gpu_proc_mb += mb(ws),
            _ => {}
        }
    }
    s.procs = list.len();
    Ok(s)
}

/// Percent of one core used by the tree between two samples.
pub fn cpu_pct(a: &Sample, b: &Sample) -> f64 {
    let wall = b.at.unwrap().duration_since(a.at.unwrap()).as_secs_f64();
    if wall <= 0.0 {
        return 0.0;
    }
    (b.cpu_100ns - a.cpu_100ns) as f64 / 1e7 / wall * 100.0
}

/// Hides the top-level window of the process (what the tray does when the window is closed): the page then becomes `hidden` for Chromium.
pub fn hide_window(pid: u32) -> Res<()> {
    let ps = format!(
        "Add-Type -Namespace W -Name U -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool ShowWindow(System.IntPtr h, int c); [DllImport(\"user32.dll\")] public static extern bool IsWindowVisible(System.IntPtr h);'; $h=(Get-Process -Id {pid}).MainWindowHandle; if($h -ne 0){{ [W.U]::ShowWindow($h, 0) | Out-Null; if([W.U]::IsWindowVisible($h)){{ 'still visible' }} else {{ 'hidden' }} }} else {{ 'no window' }}"
    );
    let out = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).stderr(Stdio::null()).output()?;
    let s = String::from_utf8_lossy(&out.stdout);
    if s.trim() == "hidden" {
        Ok(())
    } else {
        Err(format!("could not hide the window: {s}").into())
    }
}

/// Minimises the window of the process this run started, as its own button does.
pub fn minimise_window(pid: u32) -> Res<()> {
    let ps = format!(
        "Add-Type -Namespace W -Name U -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool ShowWindow(System.IntPtr h, int c); [DllImport(\"user32.dll\")] public static extern bool IsIconic(System.IntPtr h);'; $h=(Get-Process -Id {pid}).MainWindowHandle; if($h -ne 0){{ [W.U]::ShowWindow($h, 6) | Out-Null; if([W.U]::IsIconic($h)){{ 'minimised' }} else {{ 'still up' }} }} else {{ 'no window' }}"
    );
    let out = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).stderr(Stdio::null()).output()?;
    let s = String::from_utf8_lossy(&out.stdout);
    if s.trim() == "minimised" {
        Ok(())
    } else {
        Err(format!("could not minimise the window: {}", s.trim()).into())
    }
}

/// A black window of another process that fills the main screen, in the place of a game. It closes with this value, or by itself after `secs`.
pub struct Dummy(Child);

const DUMMY: &str = r#"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace W -Name F -MemberDefinition '[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);'
$f = New-Object System.Windows.Forms.Form
$f.Text = 'hex-perf dummy'; $f.BackColor = 'Black'; $f.FormBorderStyle = 'None'; $f.StartPosition = 'Manual'; $f.TopMost = $true
$f.Bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$script:n = 0; $script:told = $false
$t = New-Object System.Windows.Forms.Timer; $t.Interval = 100
$t.Add_Tick({
  $script:n++
  if (-not $script:told) {
    if ([W.F]::GetForegroundWindow() -eq $f.Handle) { $script:told = $true; [Console]::Out.WriteLine('front'); [Console]::Out.Flush() }
    else { [W.F]::SetForegroundWindow($f.Handle) | Out-Null }
    if ($script:n -gt 100) { $f.Close() }
  }
  if ($script:n -gt [int]$args0 * 10) { $f.Close() }
})
$f.Add_Shown({ $t.Start() })
[System.Windows.Forms.Application]::Run($f)
"#;

impl Dummy {
    /// Returns when the window is in front. Windows may refuse that to a program started from behind: a click on the black window is enough.
    pub fn open(secs: u64) -> Res<Dummy> {
        let script = format!("$args0 = {secs}\n{DUMMY}");
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Sta", "-Command", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let out = child.stdout.take();
        let dummy = Dummy(child);
        let mut line = String::new();
        if let Some(o) = out {
            std::io::BufRead::read_line(&mut std::io::BufReader::new(o), &mut line)?;
        }
        if line.trim() == "front" {
            Ok(dummy)
        } else {
            Err("the dummy window did not get to the front: start hex-perf from a console that is in front, or click on the black window".into())
        }
    }
}

impl Drop for Dummy {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Weak PC: the app and every process below it run on the first `n` cores only.
pub fn limit_cores(pid: u32, n: u32) -> Res<()> {
    let mask: u64 = (1u64 << n.min(63)) - 1;
    let ps = format!(
        "$all=Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId; $ids=@({pid}); $i=0; while($i -lt $ids.Count){{ $p=$ids[$i]; $all | Where-Object {{ $_.ParentProcessId -eq $p }} | ForEach-Object {{ $ids += $_.ProcessId }}; $i++ }}; foreach($id in $ids){{ try {{ (Get-Process -Id $id).ProcessorAffinity = [IntPtr]{mask} }} catch {{}} }}"
    );
    Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).stderr(Stdio::null()).output()?;
    Ok(())
}

/// Priority class of the app process ("Normal", "BelowNormal", ...).
pub fn priority_class(pid: u32) -> String {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-Process -Id {pid}).PriorityClass")])
        .stderr(Stdio::null())
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}
