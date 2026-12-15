
param([Parameter(Mandatory)][string]$Release,[Parameter(Mandatory)][string]$ProofRoot,[ValidatePattern('^v1\.9\.0-preview\.[1-9][0-9]{0,8}$')][string]$BaseTag='v1.9.0-preview.22', [string]$UpdateRelease, [ValidatePattern('^v1\.9\.0-preview\.[1-9][0-9]{0,8}$')][string]$UpdateTag='v1.9.0-preview.23', [switch]$InstallOnly, [switch]$VerifySoundPack)
$ErrorActionPreference='Stop'
Push-Location -LiteralPath (Split-Path $PSScriptRoot)
$root=(New-Item -ItemType Directory -Path $ProofRoot).FullName
$setup=(Get-Item -LiteralPath (Join-Path $Release 'AnimoriPoe-Setup-win-x64.exe')).FullName
$app=(Get-Item -LiteralPath (Join-Path $Release 'AnimoriPoe-App-win-x64.exe')).FullName
$tag=$BaseTag; $next=$UpdateTag; $baseNumber=[int]($tag.Split('.')[-1])
$target=Join-Path ([IO.Path]::GetFullPath($env:CARGO_TARGET_DIR,(Get-Location).Path)) 'debug'
$vars=@{}
foreach($n in 'ANIMORI_RELEASE_TAG','ANIMORI_SETUP_EMBED','ANIMORI_EMBED_SHA256','ANIMORI_DISTRIBUTION_TEST','LOCALAPPDATA'){
  $vars[$n]=[Environment]::GetEnvironmentVariable($n,'Process')
}
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class AnimoriIsolatedInstall {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  private struct STARTUPINFO {
    public int cb;
    public string reserved, desktop, title;
    public int x,y,xSize,ySize,xCount,yCount,fill,flags;
    public short show,reservedBytes;
    public IntPtr reservedData, input, output, error;
  }
  [StructLayout(LayoutKind.Sequential)] private struct PINFO {
    public IntPtr process, thread;
    public uint pid, tid;
  }
  private delegate bool WindowsCallback(IntPtr w, IntPtr p);
  [DllImport("user32",CharSet=CharSet.Unicode,SetLastError=true)]
  private static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr modes,uint flags,uint access,IntPtr attributes);
  [DllImport("user32")] private static extern bool CloseDesktop(IntPtr d);
  [DllImport("user32")] private static extern bool EnumDesktopWindows(IntPtr d,WindowsCallback cb,IntPtr p);
  [DllImport("user32")] private static extern bool EnumChildWindows(IntPtr w,WindowsCallback cb,IntPtr p);
  [DllImport("user32")] private static extern uint GetWindowThreadProcessId(IntPtr w,out uint p);
  [DllImport("user32")] private static extern int GetDlgCtrlID(IntPtr w);
  [DllImport("user32",CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr w,StringBuilder s,int n);
  [DllImport("user32",CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr w,StringBuilder s,int n);
  [DllImport("user32")] private static extern bool PostMessage(IntPtr w,uint msg,IntPtr a,IntPtr b);
  [DllImport("kernel32", CharSet=CharSet.Unicode,SetLastError=true)]
  private static extern bool CreateProcess(string exe, StringBuilder args, IntPtr xp, IntPtr xt,bool inherit,uint flags,IntPtr env,string cwd,ref STARTUPINFO si,out PINFO pi);
  [DllImport("kernel32")] private static extern bool CloseHandle(IntPtr p);
  [DllImport("kernel32")] private static extern uint WaitForSingleObject(IntPtr p, uint ms);
  [DllImport("kernel32")] private static extern bool GetExitCodeProcess(IntPtr p,out uint ret);
  [DllImport("kernel32")] private static extern bool TerminateProcess(IntPtr p,uint status);
  public static string Install(string exe,string cwd,string expectedTag) {
    var desktop = "AnimoriInstall" + Guid.NewGuid().ToString("N");
    var d=CreateDesktop(desktop,IntPtr.Zero,IntPtr.Zero,0,0x1ff,IntPtr.Zero);
    if(d==IntPtr.Zero) throw new Exception("Disposable desktop creation failed");
    PINFO p=new PINFO();
    try {
      var si=new STARTUPINFO{cb=Marshal.SizeOf<STARTUPINFO>(),desktop=desktop};
      var cmd=new StringBuilder("\""+exe+"\" --no-shortcut");
      if(!CreateProcess(exe,cmd,IntPtr.Zero,IntPtr.Zero,false,0,IntPtr.Zero,cwd,ref si,out p))
        throw new Exception("Cannot open actual installer on private desktop.");
      var dialogs=new List<string>();
      var responses=new HashSet<IntPtr>();
      for(int n=0;n<300;n++) {
        if(WaitForSingleObject(p.process,0)==0) {
          uint ret; GetExitCodeProcess(p.process,out ret);
          if(ret==0 && dialogs.Count==2) return string.Join(" | ",dialogs);
          throw new Exception("Unexpected installer exit "+ret+" "+string.Join(" | ",dialogs));
        }
        EnumDesktopWindows(d,(w,param)=>{
          uint pid;GetWindowThreadProcessId(w,out pid);
          if(pid!=p.pid||responses.Contains(w))return true;
          var klass=new StringBuilder(40);GetClassName(w,klass,klass.Capacity);
          if(klass.ToString()!="#32770")return true;
          var body=new StringBuilder();
          EnumChildWindows(w,(child,ctx)=>{
             var label=new StringBuilder(2500);GetWindowText(child,label,label.Capacity);
             body.AppendLine(label.ToString());
             return true;
          },IntPtr.Zero);
          var text=body.ToString();
          if(text.Contains("Install Animori Poe for this Windows user?") && dialogs.Count==0) {
             responses.Add(w);dialogs.Add("Accepted actual setup confirmation");PostMessage(w,0x0111,(IntPtr)6,IntPtr.Zero);
          } else if(text.Contains("Installed "+expectedTag) && dialogs.Count==1) {
             responses.Add(w);dialogs.Add("Verified completion and declined launching the app");PostMessage(w,0x0111,(IntPtr)7,IntPtr.Zero);
          } else if(text.Length>15) throw new Exception("Unexpected installer dialog: "+text);
          return true;
        },IntPtr.Zero);
        Thread.Sleep(50);
      }
      throw new Exception("Installer did not finish on the disposable desktop.");
    } finally {
      if(p.process!=IntPtr.Zero) {
        if(WaitForSingleObject(p.process,0)!=0) TerminateProcess(p.process,2);
        CloseHandle(p.process);CloseHandle(p.thread);
      }
      CloseDesktop(d);
    }
  }
}
'@
function Invoke-Proof($exe,[string[]]$arguments,[int]$expected) {
  $si=[Diagnostics.ProcessStartInfo]::new($exe)
  $si.UseShellExecute=$false; $si.CreateNoWindow=$true
  $si.RedirectStandardOutput=$true; $si.RedirectStandardError=$true
  foreach($a in $arguments){ $si.ArgumentList.Add($a) }
  $proc=[Diagnostics.Process]::Start($si)
  $out=$proc.StandardOutput.ReadToEndAsync(); $err=$proc.StandardError.ReadToEndAsync()
  if(!$proc.WaitForExit(15000)){ $proc.Kill(); throw "Verification timed out." }
  if($proc.ExitCode -ne $expected){throw "Unexpected exit $($proc.ExitCode): $($err.Result) $($out.Result)"}
  return $out.Result.Trim()
}
function New-Metadata($file,$Tag,$immutable,$dest) {
  $repo='BrunjiGer/animori-poe-rust'
  $sha=(Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()
  $size=(Get-Item -LiteralPath $file).Length
  $obj=@(@{tag_name=$Tag;html_url="https://github.com/$repo/releases/tag/$Tag";draft=$false;prerelease=$true;immutable=$immutable;
    assets=@(@{name='AnimoriPoe-App-win-x64.exe';state='uploaded';browser_download_url="https://github.com/$repo/releases/download/$Tag/AnimoriPoe-App-win-x64.exe";size=$size;digest="sha256:$sha"})})
  ConvertTo-Json -InputObject $obj -Depth 10 | Set-Content -LiteralPath $dest -Encoding utf8
}
try {
  # The production setup is invoked exactly through its confirmation, with no shortcut and no runtime launch in this isolated test.
  $env:LOCALAPPDATA=(New-Item -ItemType Directory -Path (Join-Path $root 'production-profile')).FullName
  [AnimoriIsolatedInstall]::Install($setup,$root,$tag)
  $installed=Join-Path $env:LOCALAPPDATA 'Programs/AnimoriPoe'
  $state=Get-Content -LiteralPath (Join-Path $installed 'release-state.json') -Raw|ConvertFrom-Json
  if($state.active.tag -ne $tag -or $state.highest -ne $baseNumber){throw 'Wrong initial active release.'}
  $installedApp=Join-Path $installed "versions/$tag/AnimoriPoe-App-win-x64.exe"
  if((Get-FileHash -LiteralPath $app).Hash -ne (Get-FileHash -LiteralPath $installedApp).Hash){throw 'Installed payload differs from published payload.'}
  $null=Invoke-Proof $installedApp @('--distribution-health',$tag) 0
  if(Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'AnimoriPoe')){throw 'Initial setup created gameplay or settings state.'}

  if($VerifySoundPack){
    Invoke-Proof $installedApp @('--sound-pack-public-health') 0
  }
  if($InstallOnly){
    'PASS: exact setup payload verified in disposable Windows profile; no production app/process, system shortcut or settings touched.'
    return
  }

  # The harness-only setup injects public-looking GitHub JSON without network or UI.
  # This feature is never compiled into the shipped setup.
  Remove-Item Env:ANIMORI_SETUP_EMBED,Env:ANIMORI_EMBED_SHA256 -ErrorAction SilentlyContinue
  if ($UpdateRelease) {
    $newApp=(Get-Item -LiteralPath (Join-Path $UpdateRelease 'AnimoriPoe-App-win-x64.exe')).FullName
    $null=Invoke-Proof $newApp @('--distribution-health',$next) 0
  } else {
  $env:ANIMORI_RELEASE_TAG=$next
  cargo build --locked --offline -p animori-desktop --bin animori-desktop
  if($LASTEXITCODE){throw 'Fixture app failed to build.'}
  $newApp=Join-Path $root 'LocalFixture-Next.exe'; Copy-Item -LiteralPath (Join-Path $target 'animori-desktop.exe') -Destination $newApp
  }
  $env:ANIMORI_RELEASE_TAG=$tag
  $env:ANIMORI_SETUP_EMBED=$app
  $env:ANIMORI_EMBED_SHA256=(Get-FileHash -LiteralPath $app).Hash.ToLowerInvariant()
  cargo build --locked --offline -p animori-desktop --bin animori-setup --features distribution-fixture
  if($LASTEXITCODE){throw 'Fixture setup failed to build.'}
  $fixture=Join-Path $target 'animori-setup.exe'
  $env:ANIMORI_DISTRIBUTION_TEST='1'
  $env:LOCALAPPDATA=(New-Item -ItemType Directory -Path (Join-Path $root 'fixture-update-profile')).FullName
  $launcher=Join-Path $env:LOCALAPPDATA 'Programs/AnimoriPoe/AnimoriPoe.exe'
  if((Invoke-Proof $fixture @('--proof-install') 0) -ne $tag){throw 'Wrong fixture install result.'}
  $data=(New-Item -ItemType Directory -Path (Join-Path $env:LOCALAPPDATA 'AnimoriPoe/Filters') -Force).Parent.FullName
  Set-Content -LiteralPath (Join-Path $data 'settings.json') -Value '{"priceUnit":"chaos"}'
  Set-Content -LiteralPath (Join-Path $data 'farm-ledger.json') -Value '{"Runs":[]}'
  Set-Content -LiteralPath (Join-Path $data 'economy-preview.json') -Value '{"league":"Fixture"}'
  Set-Content -LiteralPath (Join-Path $data 'Filters/profile.json') -Value '{}'
  $files=(Get-ChildItem -LiteralPath $data -Recurse -File).FullName
  $baseline=(Get-FileHash -LiteralPath $files).Hash -join ';'
  $yes=Join-Path $root 'GitHub-new.json'; $no=Join-Path $root 'GitHub-mutable.json'; $eq=Join-Path $root 'GitHub-equal.json'
  New-Metadata $newApp $next $true $yes; New-Metadata $newApp $next $false $no; New-Metadata $app $tag $true $eq
  $null=Invoke-Proof $launcher @('--proof-update',$eq,$app) 1
  $null=Invoke-Proof $launcher @('--proof-update',$no,$newApp) 1
  $null=Invoke-Proof $launcher @('--proof-update',$yes,$app) 1
  if((Invoke-Proof $launcher @('--proof-active') 0) -ne $tag){throw 'Rejected update changed installed version.'}
  if((Invoke-Proof $launcher @('--proof-update',$yes,$newApp) 0) -ne $next){throw 'GitHub metadata simulation did not update.'}
  if((Invoke-Proof $launcher @('--proof-active') 0) -ne $next){throw 'Updated app failed health or version.'}
  if((Invoke-Proof $launcher @('--proof-rollback') 0) -ne $tag){throw 'Rollback failed.'}
  if((Invoke-Proof $launcher @('--proof-active') 0) -ne $tag){throw 'Restored app failed health.'}
  $null=Invoke-Proof $launcher @('--proof-update',$yes,$newApp) 1
  $null=Invoke-Proof $launcher @('--proof-rollback') 1
  if(((Get-FileHash -LiteralPath $files).Hash -join ';') -ne $baseline){throw 'Profile data changed during update or rollback.'}
  'PASS: exact unsigned distribution setup dialog and verified offline install, equal/mutable/tampered rejection, higher fixture update, rollback, anti-replay, preserved settings/ledger/cache/Sound Pack data. No game or installed profile used.'
} finally {
  foreach($n in $vars.Keys) {
    if($null -eq $vars[$n]) { Remove-Item -LiteralPath ('Env:'+$n) -ErrorAction SilentlyContinue}
    else {[Environment]::SetEnvironmentVariable($n,$vars[$n],'Process')}
  }
  Pop-Location
}
