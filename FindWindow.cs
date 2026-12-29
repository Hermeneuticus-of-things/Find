using System;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
public class FindWindow : Form {
 [DllImport("shell32.dll",CharSet=CharSet.Unicode)] static extern int SetCurrentProcessExplicitAppUserModelID(string id);
 public bool Grip {get;set;}
 public FindWindow(){SetCurrentProcessExplicitAppUserModelID("Havis.Find.Desktop");ShowInTaskbar=true;ShowIcon=true;}
 protected override void WndProc(ref Message m){
  base.WndProc(ref m);
  if(!Grip || m.Msg!=0x84 || m.Result.ToInt32()!=1)return;
  var pt=PointToClient(new Point(unchecked((int)m.LParam.ToInt64())));
  bool l=pt.X<7,r=pt.X>=ClientSize.Width-7,b=pt.Y>=ClientSize.Height-7,t=pt.Y<7;
  m.Result=(IntPtr)(b?(l?16:r?17:15):t?(l?13:r?14:12):l?10:r?11:pt.X<54&&pt.Y<60?2:1);
 }
}
public class FindPalette : ProfessionalColorTable {
 readonly Color bg,hover,accent;
 public FindPalette(Color b, Color h, Color a){bg=b;hover=h;accent=a;UseSystemColors=false;}
 public override Color ToolStripDropDownBackground=>bg;
 public override Color MenuBorder=>hover;
 public override Color MenuItemSelected=>hover;
 public override Color MenuItemSelectedGradientBegin=>hover;
 public override Color MenuItemSelectedGradientEnd=>hover;
 public override Color MenuItemBorder=>accent;
 public override Color ImageMarginGradientBegin=>bg;
 public override Color ImageMarginGradientMiddle=>bg;
 public override Color ImageMarginGradientEnd=>bg;
 public override Color CheckBackground=>accent;
 public override Color CheckSelectedBackground=>accent;
 public override Color CheckPressedBackground=>accent;
}
