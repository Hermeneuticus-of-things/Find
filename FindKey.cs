using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;
public sealed class FindKey : NativeWindow, IDisposable {
 [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h,int id,uint mod,uint key);
 [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr h,int id);
 [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);
 bool pending;
 public bool Registered {get;private set;}
 public bool Take(){bool value=pending;pending=false;return value;}
 public FindKey(uint modifiers,uint key){
  CreateHandle(new CreateParams{Caption="Find.Shortcut"});
  Registered=RegisterHotKey(Handle,93,modifiers|0x4000,key);
 }
 protected override void WndProc(ref Message m){
  if(m.Msg==0x312 && m.WParam.ToInt32()==93){pending=true;return;}
  base.WndProc(ref m);
 }
 public void Dispose(){
  if(Registered)UnregisterHotKey(Handle,93);
  Registered=false;
  DestroyHandle();
 }
}
