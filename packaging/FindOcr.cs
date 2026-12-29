// Local one-shot x64 bridge to Tesseract 5.5.4. No Python or network dependency.
using System;
using System.IO;
using System.Text;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class FindOcr {
 const string Api="tesseract55-a353c6df28c139558755a8cce82db953.dll";
 [DllImport("kernel32",CharSet=CharSet.Unicode,SetLastError=true)]static extern IntPtr LoadLibraryEx(string name,IntPtr reserved,int flags);
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern IntPtr TessBaseAPICreate();
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern int TessBaseAPIInit3(IntPtr api,byte[] dir,string langs);
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern void TessBaseAPISetImage(IntPtr api,byte[] data,int width,int height,int bpp,int stride);
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern IntPtr TessBaseAPIGetUTF8Text(IntPtr api);
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern void TessDeleteText(IntPtr text);
 [DllImport(Api,CallingConvention=CallingConvention.Cdecl)]static extern void TessBaseAPIDelete(IntPtr api);
 public static string Read(Stream stream){
  string root=Path.GetFullPath(Path.Combine(Path.GetDirectoryName(typeof(FindOcr).Assembly.Location),@"..\..\models\ocr-lab"));
  string dll=Path.Combine(root,@"lib\tesserocr.libs",Api);
  if(LoadLibraryEx(dll,IntPtr.Zero,0x900)==IntPtr.Zero)throw new IOException("OCR runtime unavailable");
  Environment.SetEnvironmentVariable("OMP_THREAD_LIMIT","1");
  Environment.SetEnvironmentVariable("TESSDATA_PREFIX",null);
  using(var image=Image.FromStream(stream,false,false)){
   int w=image.Width,h=image.Height;if(w<=1400 && h<=1400){w*=2;h*=2;}
   if(w>4096||h>4096||w*h>12000000)throw new IOException("Image limit");
   using(var b=new Bitmap(w,h,PixelFormat.Format24bppRgb)){
    using(var g=Graphics.FromImage(b)){g.Clear(Color.White);g.InterpolationMode=System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;g.DrawImage(image,0,0,w,h);}
    var bits=b.LockBits(new Rectangle(0,0,w,h),ImageLockMode.ReadOnly,PixelFormat.Format24bppRgb);
    var pixels=new byte[w*h];var row=new byte[w*3];
    try{
     for(int y=0;y<h;y++){
      Marshal.Copy(IntPtr.Add(bits.Scan0,y*bits.Stride),row,0,row.Length);
      for(int x=0;x<w;x++){int i=3*x;pixels[y*w+x]=(byte)((29*row[i]+150*row[i+1]+77*row[i+2])>>8);}
     }
    }finally{b.UnlockBits(bits);}
    long avg=0;foreach(byte px in pixels)avg+=px;
    if(avg<100L*pixels.Length)for(int i=0;i<pixels.Length;i++)pixels[i]=(byte)(255-pixels[i]);
    IntPtr a=TessBaseAPICreate();
    if(a==IntPtr.Zero)throw new IOException("OCR engine unavailable");
    try{
     if(TessBaseAPIInit3(a,Encoding.UTF8.GetBytes(root+"\0"),"ron+eng+fra+deu+spa+ita")!=0)throw new IOException("OCR model initialization failed");
     TessBaseAPISetImage(a,pixels,w,h,1,w);
     var text=TessBaseAPIGetUTF8Text(a);
     if(text==IntPtr.Zero)throw new IOException("OCR failed");
     try{int n=0;while(n<2097152&&Marshal.ReadByte(text,n)!=0)n++;
      if(n==2097152)throw new IOException("OCR text limit");
      var buf=new byte[n];Marshal.Copy(text,buf,0,n);return Encoding.UTF8.GetString(buf);
     }finally{TessDeleteText(text);}
    }finally{TessBaseAPIDelete(a);}
   }
  }
 }
 public static int Main(string[] args){
  try{using(var input=File.OpenRead(args[0].StartsWith(@"\\?\") ? args[0].Substring(4) : args[0])){if(input.Length>8388608)return 2;Console.OutputEncoding=new UTF8Encoding(false);Console.Write(Read(input));return 0;}}
  catch(Exception e){Console.Error.WriteLine(e.Message);return 1;}
 }
}
