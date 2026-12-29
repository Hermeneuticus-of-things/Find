"""Synthetic fixtures only. No packages beyond Python's standard library."""
from pathlib import Path
import sys, zipfile, zlib
from email.message import EmailMessage
from email.policy import SMTP
root=Path(sys.argv[1])
docs=root/'docs'
docs.mkdir()
(docs/'unicode.txt').write_bytes('Zăpadă la munte'.encode('utf-16'))
msg=EmailMessage(policy=SMTP)
msg['From']='Synthetic <example@example.invalid>'
msg['Subject']='Lunar dispatch'
msg.set_content('Cosmic report')
msg.add_attachment(b'never index attachment',maintype='application',subtype='octet-stream',filename='attachment.bin')
(docs/'demo.eml').write_bytes(msg.as_bytes())
with zipfile.ZipFile(docs/'sample.docx','w',zipfile.ZIP_DEFLATED) as z:
 z.writestr('[Content_Types].xml','<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
 z.writestr('_rels/.rels','<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
 z.writestr('word/document.xml','<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Solar </w:t></w:r><w:r><w:t>eclipse &amp; light</w:t></w:r></w:p></w:body></w:document>')
with zipfile.ZipFile(docs/'names.zip','w') as z:
 z.writestr('folder/beacon.txt','hidden archive payload')
 z.writestr('credentials.txt','excluded')
for name,key,value in [('traversal','../unsafe.txt','bad'),('ratio','oversize.txt','A'*200000)]:
 with zipfile.ZipFile(docs/(name+'.zip'),'w',zipfile.ZIP_DEFLATED) as z:z.writestr(key,value)
(docs/'broken.pdf').write_bytes(b'%PDF-1.6\ntruncated')
def stream(data,attrs=b''):
 return b'<< '+attrs+b' /Length %d >>\nstream\n'%len(data)+data+b'\nendstream'
jpeg=(root/'scan.jpg').read_bytes()
objects=[
 b'<< /Type /Catalog /Pages 2 0 R >>',
 b'<< /Type /Pages /Count 2 /Kids [3 0 R 6 0 R] >>',
 b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 200] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
 b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
 stream(zlib.compress(b'BT /F1 30 Tf 20 60 Td (Native nebula) Tj ET'),b'/Filter /FlateDecode'),
 b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 200] /Resources << /XObject << /Im 8 0 R >> >> /Contents 7 0 R >>',
 stream(b'q 560 0 0 98 20 50 cm /Im Do Q'),
 stream(jpeg,b'/Type /XObject /Subtype /Image /Width 800 /Height 140 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /DCTDecode')]
pdf=b'%PDF-1.5\n%\xe2\xe3\xcf\xd3\n'
offsets=[]
for i,obj in enumerate(objects,1):
 offsets.append(len(pdf));pdf+=b'%d 0 obj\n'%i+obj+b'\nendobj\n'
xref=len(pdf)
pdf+=b'xref\n0 9\n0000000000 65535 f \n'+b''.join(b'%010d 00000 n \n'%n for n in offsets)
pdf+=b'trailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n'%xref
(docs/'mixed.pdf').write_bytes(pdf)
