using System;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
public class FindWindow : Form {
 [DllImport("shell32.dll",CharSet=CharSet.Unicode)] static extern int SetCurrentProcessExplicitAppUserModelID(string id);
 [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h,int id,ref int value,int size);
 bool grip;
 TextBox query;
 Color accent;
 public bool Grip {get{return grip;}set{grip=value;SetOutline();}}
 public FindWindow SearchFrame(TextBox field,Color background,Color focus) {
  if(query!=field){
   query=field;
   field.GotFocus+=RefreshFrame;field.LostFocus+=RefreshFrame;
   field.SizeChanged+=RefreshFrame;field.LocationChanged+=RefreshFrame;
  }
  accent=focus;field.BackColor=background;
  DoubleBuffered=true;Invalidate();return this;
 }
 void RefreshFrame(object sender,EventArgs e){Invalidate(new Rectangle(0,0,ClientSize.Width,68));}
 static System.Drawing.Drawing2D.GraphicsPath Rounded(Rectangle bounds,int d){
  var p=new System.Drawing.Drawing2D.GraphicsPath();
  p.AddArc(bounds.Left,bounds.Top,d,d,180,90);
  p.AddArc(bounds.Right-d,bounds.Top,d,d,270,90);
  p.AddArc(bounds.Right-d,bounds.Bottom-d,d,d,0,90);
  p.AddArc(bounds.Left,bounds.Bottom-d,d,d,90,90);
  p.CloseFigure();return p;
 }
 void SetOutline(){
  if(!grip || ClientSize.Width<68 || ClientSize.Height<68 || WindowState==FormWindowState.Maximized){Region=null;return;}
  using(var path=Rounded(ClientRectangle,ClientSize.Height==68?68:40))Region=new Region(path);
 }
 protected override void OnHandleCreated(EventArgs e){
  base.OnHandleCreated(e);
  if(FormBorderStyle!=FormBorderStyle.None){int round=2;DwmSetWindowAttribute(Handle,33,ref round,4);}
 }
 protected override void OnSizeChanged(EventArgs e){base.OnSizeChanged(e);if(grip)SetOutline();}
 protected override void OnPaint(PaintEventArgs e){
  base.OnPaint(e);
  if(query==null || query.IsDisposed || !grip || query.Width<50)return;
  var bounds=new Rectangle(query.Left-18,9,query.Width+36,49);
  using(var shape=Rounded(bounds,bounds.Height))
  using(var fill=new SolidBrush(query.BackColor))
  using(var pen=new Pen(query.Focused?accent:Color.FromArgb(110,ForeColor),query.Focused?2:1)){
   e.Graphics.SmoothingMode=System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
   e.Graphics.FillPath(fill,shape);e.Graphics.DrawPath(pen,shape);
  }
 }
 protected override void OnMouseDown(MouseEventArgs e){
  base.OnMouseDown(e);
  if(query!=null && grip && e.Y>=9 && e.Y<=58 && e.X>=query.Left-18 && e.X<=query.Right+18)query.Focus();
 }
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

// Paint the entire native header, including the unused end. Keep native
// hit testing, resizing, sorting and virtual row painting.
public sealed class FindResults : ListView {
 [StructLayout(LayoutKind.Sequential)] struct Rect {public int left,top,right,bottom;}
 [StructLayout(LayoutKind.Sequential)] struct Draw {
  public IntPtr sender,id; public int code,stage; public IntPtr dc; public Rect clip;
 }
 [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr wp,IntPtr lp);
 [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr wp,out Rect r);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] static extern bool InvalidateRect(IntPtr h,IntPtr rect,bool erase);
 IntPtr Header {get{return SendMessage(Handle,0x101f,IntPtr.Zero,IntPtr.Zero);}}
 public void RefreshHeader(){
  if(!IsHandleCreated)return;
  var h=Header;if(h!=IntPtr.Zero)InvalidateRect(h,IntPtr.Zero,false);
 }
 protected override void WndProc(ref Message m){
  if(m.Msg==0x4e && m.LParam!=IntPtr.Zero && Marshal.ReadInt32(m.LParam,2*IntPtr.Size)==-12){
   var d=Marshal.PtrToStructure<Draw>(m.LParam);
   Rect area;
   if(d.stage==1 && d.sender==Header && d.dc!=IntPtr.Zero && GetClientRect(d.sender,out area)){
    using(var g=Graphics.FromHdc(d.dc))
    using(var bg=new SolidBrush(BackColor))
    using(var fg=new SolidBrush(ForeColor))
    using(var fmt=new StringFormat{LineAlignment=StringAlignment.Center,FormatFlags=StringFormatFlags.NoWrap,Trimming=StringTrimming.EllipsisCharacter}){
     g.FillRectangle(bg,0,0,area.right,area.bottom);
     int pad=Math.Max(4,DeviceDpi/16);
     for(int i=0;i<Columns.Count;i++){
      Rect r;
      if(SendMessage(d.sender,0x1207,(IntPtr)i,out r)==IntPtr.Zero || r.right-r.left<=2*pad)continue;
      g.DrawString(Columns[i].Text,Font,fg,new RectangleF(r.left+pad,r.top,r.right-r.left-2*pad,r.bottom-r.top),fmt);
     }
    }
    m.Result=(IntPtr)4;return;
   }
  }
  base.WndProc(ref m);
 }
}
