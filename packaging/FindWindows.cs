using System;
using System.IO;
using System.IO.Compression;
using System.Windows.Forms;
using System.Diagnostics;
using System.Reflection;
using System.Security.Principal;
using System.Security.AccessControl;
using System.Drawing;
using Microsoft.Win32;

[assembly: AssemblyVersion("0.5.2.0")]
[assembly: AssemblyFileVersion("0.5.2.0")]
#if SETUP
[assembly: AssemblyProduct("Find Setup")]
#else
[assembly: AssemblyProduct("Find")]
#endif
static class FindWindows {
 static string programs=Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
 static string root=Path.Combine(programs,"Find");
 static string exe=Path.Combine(root,"Find.exe");
 static string pwsh=Path.Combine(programs,@"PowerShell\7\pwsh.exe");
 const string run=@"Software\Microsoft\Windows\CurrentVersion\Run";
 [STAThread] static void Main(string[] args){
  try{
   string arg=args.Length==1?args[0]:"";
#if BOOT
   Process.Start(new ProcessStartInfo(exe,"--background"){UseShellExecute=true,Verb="runas"});
#else
   if(!new WindowsPrincipal(WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator))throw new Exception("Find necesită drepturi de administrator.");
   Application.EnableVisualStyles();
   if(!File.Exists(pwsh))throw new Exception("Este necesar PowerShell 7 în Program Files.");
#if SETUP
   if(arg=="--upgrade"){
    if(!File.Exists(exe)||File.Exists(Path.Combine(root,@"target\debug\FindOcr.exe"))||
       new Version(FileVersionInfo.GetVersionInfo(exe).FileVersion)>=Assembly.GetExecutingAssembly().GetName().Version)
     throw new Exception("Use the interactive Find installer.");
    Install(Registry.GetValue(@"HKEY_CURRENT_USER\"+run,"Find.Search.Desktop",null)!=null,false);
    Process.Start(exe,"--background");
   }else Wizard();
#else
   if(!String.Equals(Application.ExecutablePath,exe,StringComparison.OrdinalIgnoreCase))throw new Exception("Pornește Find din Program Files.");
   string opt=arg=="--background"?" -Background":arg=="--settings"?" -Setup":arg=="--window"?" -Window":"";
   var info=new ProcessStartInfo(pwsh,"-NoProfile -NonInteractive -File \""+Path.Combine(root,"Find.ps1")+"\""+opt);
   info.UseShellExecute=false; info.CreateNoWindow=true; info.WorkingDirectory=root;
   info.EnvironmentVariables["PSModulePath"]=Path.Combine(Path.GetDirectoryName(pwsh),"Modules")+";"+Path.Combine(Environment.SystemDirectory,@"WindowsPowerShell\v1.0\Modules");
   info.EnvironmentVariables["FIND_INSTALLED"]="1";
   info.EnvironmentVariables["FIND_LAUNCHER"]=Process.GetCurrentProcess().Id.ToString();
   while(true)using(var p=Process.Start(info)){p.WaitForExit();
    if(p.ExitCode==23){info.Arguments="-NoProfile -NonInteractive -File \""+Path.Combine(root,"Find.ps1")+"\" -Setup";continue;}
    if(p.ExitCode!=0)throw new Exception("Find nu a pornit. Verifică sursa și permisiunile.");break;}
#endif
#endif
  }catch(Exception e){MessageBox.Show(e.Message,"Find",MessageBoxButtons.OK,MessageBoxIcon.Warning);Environment.ExitCode=1;}
 }
#if SETUP

 static void StopInstalled(){
  // Only the installed launcher and its exact Find.ps1 child in this session.
  int session=Process.GetCurrentProcess().SessionId;
  var workers=new System.Collections.Generic.HashSet<int>();
  // 0.3.1 relaunched its own setup without keeping the original launcher alive.
  // Its Find-specific stop event still has that original launcher's process ID.
  using(var jobs=new System.Management.ManagementObjectSearcher("SELECT ParentProcessId,ExecutablePath FROM Win32_Process WHERE Name='havis-search-core.exe' AND SessionId="+session))
  using(var rows=jobs.Get())foreach(System.Management.ManagementObject job in rows){
   if(!String.Equals(job["ExecutablePath"] as string,Path.Combine(root,@"target\debug\havis-search-core.exe"),StringComparison.OrdinalIgnoreCase))continue;
   int owner=Convert.ToInt32(job["ParentProcessId"]);
   using(var lookup=new System.Management.ManagementObjectSearcher("SELECT ExecutablePath,CommandLine,ParentProcessId FROM Win32_Process WHERE ProcessId="+owner+" AND Name='pwsh.exe' AND SessionId="+session))
   using(var results=lookup.Get())foreach(System.Management.ManagementObject ui in results){
    string args=ui["CommandLine"] as string;
    if(!String.Equals(ui["ExecutablePath"] as string,pwsh,StringComparison.OrdinalIgnoreCase) || args==null ||
      !args.EndsWith(" -NoProfile -File \""+Path.Combine(root,"Find.ps1")+"\" -Setup",StringComparison.OrdinalIgnoreCase))continue;
    int former=Convert.ToInt32(ui["ParentProcessId"]);
    try{
     using(var proc=Process.GetProcessById(owner))
     using(var signal=System.Threading.EventWaitHandle.OpenExisting(@"Local\Find.Windows.Stop."+former)){
      signal.Set();proc.WaitForExit(6000);
     }
    }catch(System.Threading.WaitHandleCannotBeOpenedException){}catch(ArgumentException){}
   }
  }
  foreach(Process app in Process.GetProcessesByName("Find")){
   using(app){
    if(app.HasExited || app.SessionId!=session || !String.Equals(app.MainModule.FileName,exe,StringComparison.OrdinalIgnoreCase))continue;
    try{using(var signal=System.Threading.EventWaitHandle.OpenExisting(@"Local\Find.Windows.Stop."+app.Id)){signal.Set();}}
    catch(System.Threading.WaitHandleCannotBeOpenedException){}
    if(app.WaitForExit(900))continue;
    using(var query=new System.Management.ManagementObjectSearcher("SELECT ProcessId,CommandLine FROM Win32_Process WHERE Name='pwsh.exe' AND ParentProcessId="+app.Id))
    using(var children=query.Get()){
     foreach(System.Management.ManagementObject child in children){
      string cmd=child["CommandLine"] as string;
      string script=" -File \""+Path.Combine(root,"Find.ps1")+"\"";
      if(cmd==null || cmd.IndexOf(script,StringComparison.OrdinalIgnoreCase)<0)continue;
      using(Process ui=Process.GetProcessById(Convert.ToInt32(child["ProcessId"]))){
       if(ui.SessionId!=session || !String.Equals(ui.MainModule.FileName,pwsh,StringComparison.OrdinalIgnoreCase) || ui.StartTime<app.StartTime)continue;
       int id=ui.Id;
       using(var lookup=new System.Management.ManagementObjectSearcher("SELECT ProcessId FROM Win32_Process WHERE Name='havis-search-core.exe' AND ParentProcessId="+id))
       using(var found=lookup.Get())foreach(System.Management.ManagementObject job in found)workers.Add(Convert.ToInt32(job["ProcessId"]));
       EnumWindows(delegate(IntPtr h,IntPtr ignored){
        int owner;GetWindowThreadProcessId(h,out owner);
        if(owner==id){
         var caption=new System.Text.StringBuilder(128);
         GetWindowText(h,caption,128);
         if(caption.ToString()=="Find" || caption.ToString()=="Find – Configurare")PostMessage(h,16,IntPtr.Zero,IntPtr.Zero);
        }
        return true;
       },IntPtr.Zero);
       if(!ui.WaitForExit(5000)){
        // 0.2 can cancel WM_CLOSE when resident. Its workers only use the installed engine.
        if(app.HasExited || ui.HasExited)continue;
        ui.Kill();ui.WaitForExit(4000);
        if(!app.WaitForExit(500))app.Kill();
       }
      }
     }
    }
    if(!app.WaitForExit(5000))throw new IOException("Find nu a terminat închiderea. Reîncearcă actualizarea.");
   }
  }
  foreach(Process engine in Process.GetProcessesByName("havis-search-core")){
   using(engine){
    if(!workers.Contains(engine.Id) || engine.HasExited || engine.SessionId!=session || !String.Equals(engine.MainModule.FileName,Path.Combine(root,@"target\debug\havis-search-core.exe"),StringComparison.OrdinalIgnoreCase))continue;
    if(!engine.WaitForExit(1200)){engine.Kill();engine.WaitForExit(4000);}
   }
  }
 }
 delegate bool WindowVisitor(IntPtr h,IntPtr value);
 [System.Runtime.InteropServices.DllImport("user32.dll")]static extern bool EnumWindows(WindowVisitor visitor,IntPtr value);
 [System.Runtime.InteropServices.DllImport("user32.dll")]static extern uint GetWindowThreadProcessId(IntPtr h,out int owner);
 [System.Runtime.InteropServices.DllImport("user32.dll",CharSet=System.Runtime.InteropServices.CharSet.Unicode)]static extern int GetWindowText(IntPtr h,System.Text.StringBuilder text,int size);
 [System.Runtime.InteropServices.DllImport("user32.dll")]static extern bool PostMessage(IntPtr h,int msg,IntPtr w,IntPtr l);

 static void Wizard(){
  var f=new Form{Text="Instalare Find",ClientSize=new Size(570,370),StartPosition=FormStartPosition.CenterScreen,MaximizeBox=false,FormBorderStyle=FormBorderStyle.FixedDialog,BackColor=Color.FromArgb(24,25,27),ForeColor=Color.FromArgb(205,208,213),Font=new Font("Segoe UI",11)};
  f.Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
  var title=new Label{Text="Find",Font=new Font("Segoe UI",22),Left=26,Top=22,Width=510,Height=54};
  var body=new Label{Text="Caută în fișiere și programe cu Ctrl + Alt + F.\n\nFind pornește în fundal după instalare și indexează numele pe discurile locale. Find va cere drepturi de administrator la fiecare pornire.",Left=30,Top=90,Width=508,Height=120};
  var boot=new CheckBox{Text="Pornește la autentificarea în Windows (cu acord UAC)",Left=30,Top=223,Width=520,Height=44,Checked=true};
  var ocr=new CheckBox{Text="Include OCR local multilingv Tesseract (6 limbi)",Left=30,Top=256,Width=510,Height=34,Checked=true};
  if(Directory.Exists(root)){
   title.Text="Actualizare Find";
   boot.Checked=Registry.GetValue(@"HKEY_CURRENT_USER\"+run,"Find.Search.Desktop",null)!=null;
   ocr.Checked=File.Exists(Path.Combine(root,@"target\debug\FindOcr.exe"));
   body.Text="Find se închide la instalare și repornește în fundal. Se păstrează indexul și setările. Poți modifica opțiunile de mai jos.";
  }
  if(Array.IndexOf(Assembly.GetExecutingAssembly().GetManifestResourceNames(),"runtime")<0){ocr.Checked=false;ocr.Visible=false;}
  var next=new Button{Text="Continuă",Left=350,Top=300,Width=184,Height=42,ForeColor=Color.FromArgb(251,146,60)};
  var cancel=new Button{Text="Anulează",Left=200,Top=300,Width=130,Height=42};
  cancel.Click+=(o,e)=>f.Close();
  int step=0;
  next.Click+=(o,e)=>{
   if(step==0){step++;title.Text="Confirmă instalarea";body.Text="Destinație: "+root+"\n\nSe va crea o comandă în meniul Start. Poți limita discurile și folderele din setări.";next.Text="Instalează";return;}
   if(step==1){
    next.Enabled=false;cancel.Enabled=false;f.UseWaitCursor=true;
    try{Install(boot.Checked,ocr.Checked);}catch(Exception err){MessageBox.Show(err.Message,"Find");return;}
    finally{next.Enabled=true;cancel.Enabled=true;f.UseWaitCursor=false;}
    step++;ocr.Hide();boot.Hide();cancel.Hide();title.Text="Find este instalat";
    next.Text="Închide";
    try{
     Process.Start(exe,"--background");
     body.Text="Find pornește în fundal. Apasă Ctrl + Alt + F sau folosește pictograma Find din zona de notificări.\n\nLa prima instalare se indexează numele. Pentru text și OCR, alege sursele din Setări.";
    }catch(Exception err){body.Text="Pornește Find din meniul Start.\n"+err.Message;}
    return;
   }
   f.Close();
  };
  f.Controls.AddRange(new Control[]{title,body,boot,ocr,next,cancel});Application.Run(f);
 }
 static void Install(bool boot,bool ocr){
  bool upgrade=Directory.Exists(root);
  string data=Path.Combine(root,".havis-search");
  if(upgrade){
   foreach(string item in new[]{root,data,exe,Path.Combine(root,"Find.ps1"),Path.Combine(root,"FindLogin.exe")})
    if((File.GetAttributes(item)&FileAttributes.ReparsePoint)!=0)throw new IOException("Destinație nesigură.");
   if(File.ReadAllText(Path.Combine(root,"Find.product"))!="Find.Windows.v1")throw new IOException("Instalare necunoscută.");
   StopInstalled();
   using(File.Open(Path.Combine(data,"running.lock"),FileMode.OpenOrCreate,FileAccess.ReadWrite,FileShare.None)){}
  }
  var asm=Assembly.GetExecutingAssembly();
  var stage=Path.Combine(programs,"Find-"+Guid.NewGuid().ToString("N"));
  Directory.CreateDirectory(stage);
  foreach(var name in asm.GetManifestResourceNames()){
   if(name=="runtime"){
    if(!ocr)continue;
    using(var src=asm.GetManifestResourceStream(name))using(var zip=new ZipArchive(src,ZipArchiveMode.Read)){
     string libs=Path.Combine(stage,@"models\ocr-lab\lib");
     foreach(var e in zip.Entries){
      if(!((e.FullName.StartsWith("tesserocr.libs/") && e.Name.EndsWith(".dll"))||e.FullName.Contains(".dist-info/licenses/"))||e.Name=="")continue;
      string target=Path.GetFullPath(Path.Combine(libs,e.FullName));
      if(!target.StartsWith(libs+@"\",StringComparison.OrdinalIgnoreCase))throw new IOException();
      Directory.CreateDirectory(Path.GetDirectoryName(target));
      using(var srcFile=e.Open())using(var dst=new FileStream(target,FileMode.CreateNew,FileAccess.Write))srcFile.CopyTo(dst);
     }
    }
    continue;
   }
   if(!ocr&&(name=="FindOcr.exe"||name.EndsWith(".traineddata")))continue;
   var dest=Path.Combine(stage,name=="engine"?@"target\debug\havis-search-core.exe":name=="FindOcr.exe"?@"target\debug\FindOcr.exe":name.EndsWith(".traineddata")?@"models\ocr-lab\"+name:name);
   Directory.CreateDirectory(Path.GetDirectoryName(dest));
   using(var src=asm.GetManifestResourceStream(name))using(var dst=new FileStream(dest,FileMode.CreateNew,FileAccess.Write))src.CopyTo(dst);
  }
  File.WriteAllText(Path.Combine(stage,"Find.product"),"Find.Windows.v1");
  if(upgrade){
   string backup=Path.Combine(programs,"Find-previous-"+Guid.NewGuid().ToString("N"));
   string saved=Path.Combine(backup,".havis-search"),incoming=Path.Combine(stage,".havis-search");
   Directory.Move(root,backup);
   try{
    Directory.Move(saved,incoming);
    Directory.Move(stage,root);
   }catch{
    if(Directory.Exists(incoming))Directory.Move(incoming,saved);
    Directory.Move(backup,root);
    throw;
   }
  }else{
  var acl=new DirectorySecurity();
  acl.SetAccessRuleProtection(true,false);
  foreach(var who in new[]{WindowsIdentity.GetCurrent().User,new SecurityIdentifier(WellKnownSidType.LocalSystemSid,null),new SecurityIdentifier(WellKnownSidType.BuiltinAdministratorsSid,null)})
    acl.AddAccessRule(new FileSystemAccessRule(who,FileSystemRights.FullControl,InheritanceFlags.ContainerInherit|InheritanceFlags.ObjectInherit,PropagationFlags.None,AccessControlType.Allow));
  Directory.CreateDirectory(Path.Combine(stage,".havis-search"),acl);
  Directory.Move(stage,root);
  }
  dynamic shell=Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
  string link=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs),"Find.lnk");
  dynamic shortcut=shell.CreateShortcut(link);
  if(!File.Exists(link)||String.Equals(shortcut.TargetPath,exe,StringComparison.OrdinalIgnoreCase)){
   shortcut.TargetPath=exe;shortcut.WorkingDirectory=root;shortcut.IconLocation=Path.Combine(root,"Find.ico")+",0";shortcut.Save();
  }
  using(var k=Registry.CurrentUser.CreateSubKey(run)){
   if(boot)k.SetValue("Find.Search.Desktop","\""+Path.Combine(root,"FindLogin.exe")+"\"");
   else k.DeleteValue("Find.Search.Desktop",false);
  }
 }
#endif
}
