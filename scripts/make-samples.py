"""One file of every kind the viewer knows, good and broken ones, for UI checks and journey tests. Standard library only.
Usage: python scripts/make-samples.py <folder>"""
import hashlib, io, os, sys, zipfile

out = sys.argv[1]
os.makedirs(out, exist_ok=True)


def put(name, data):
    with open(os.path.join(out, name), "wb") as f:
        f.write(data if isinstance(data, bytes) else data.encode("utf-8"))


def pdf(pages):
    objs = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[%s]/Count %d>>" % (" ".join(f"{4 + 2 * i} 0 R" for i in range(len(pages))), len(pages)), "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"]
    for i, lines in enumerate(pages):
        body = "BT /F1 24 Tf 60 770 Td (%s) Tj /F1 12 Tf " % lines[0] + " ".join("0 -22 Td (%s) Tj" % s for s in lines[1:]) + " ET"
        objs.append("<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents %d 0 R/Resources<</Font<</F1 3 0 R>>>>>>" % (5 + 2 * i))
        objs.append("<</Length %d>>stream\n%s\nendstream" % (len(body), body))
    b, at = b"%PDF-1.4\n", []
    for i, o in enumerate(objs):
        at.append(len(b))
        b += f"{i + 1} 0 obj\n{o}\nendobj\n".encode()
    x = len(b)
    b += f"xref\n0 {len(objs) + 1}\n0000000000 65535 f \n".encode() + b"".join(b"%010d 00000 n \n" % a for a in at)
    return b + f"trailer<</Root 1 0 R/Size {len(objs) + 1}>>\nstartxref\n{x}\n%%EOF\n".encode()


words = "The boiler is checked every autumn. Turn the red valve to the right before opening the door. Write the pressure in the book on the shelf.".split(". ")
put("manual.pdf", pdf([[f"Boiler manual, part {p}"] + [f"{n + 1}. {words[n % 3]}" for n in range(28)] for p in range(1, 13)]))


def rc4(key, data):
    s, j, out = list(range(256)), 0, bytearray()
    for i in range(256):
        j = (j + s[i] + key[i % len(key)]) % 256
        s[i], s[j] = s[j], s[i]
    i = j = 0
    for c in data:
        i = (i + 1) % 256
        j = (j + s[i]) % 256
        s[i], s[j] = s[j], s[i]
        out.append(c ^ s[(s[i] + s[j]) % 256])
    return bytes(out)


def locked_pdf(password, text):
    """The oldest PDF lock (40-bit): weak, but every reader asks for the password."""
    pad = bytes.fromhex("28BF4E5E4E758A4164004E56FFFA01082E2E00B6D0683E802F0CA9FE6453697A")
    pw = (password.encode() + pad)[:32]
    o = rc4(hashlib.md5(pw).digest()[:5], pw)
    fid = b"0123456789abcdef"
    key = hashlib.md5(pw + o + (-4 & 0xFFFFFFFF).to_bytes(4, "little") + fid).digest()[:5]
    body = rc4(hashlib.md5(key + (4).to_bytes(3, "little") + bytes(2)).digest()[:10], f"BT /F1 18 Tf 40 90 Td ({text}) Tj ET".encode())
    objs = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>", b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 200]/Contents 4 0 R/Resources<</Font<</F1<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>>>", b"<</Length %d>>stream\n" % len(body) + body + b"\nendstream", b"<</Filter/Standard/V 1/R 2/O<" + o.hex().encode() + b">/U<" + rc4(key, pad).hex().encode() + b">/P -4>>"]
    b, at = b"%PDF-1.4\n", []
    for i, x in enumerate(objs):
        at.append(len(b))
        b += b"%d 0 obj\n" % (i + 1) + x + b"\nendobj\n"
    x = len(b)
    b += b"xref\n0 6\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % a for a in at)
    return b + b"trailer<</Root 1 0 R/Size 6/Encrypt 5 0 R/ID[<%s><%s>]>>\nstartxref\n%d\n%%%%EOF\n" % (fid.hex().encode(), fid.hex().encode(), x)


put("payslip.pdf", locked_pdf("open-demo", "Payslip December"))
put("broken.pdf", "this is not a pdf")

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
para = lambda t, b="": f"<w:p><w:r>{b}<w:t>{t}</w:t></w:r></w:p>"
doc = f'<?xml version="1.0"?><w:document {W}><w:body>' + para("Rent agreement", '<w:rPr><w:b/><w:sz w:val="40"/></w:rPr>') + "".join(para(f"{i}. The tenant pays the rent on the first day of each month, by bank transfer.") for i in range(1, 25)) + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>'
b = io.BytesIO()
with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
    z.writestr("[Content_Types].xml", '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
    z.writestr("_rels/.rels", '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
    z.writestr("word/document.xml", doc)
put("agreement.docx", b.getvalue())

SVG = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300"><script>window.top.pwned = 1</script><rect width="400" height="300" fill="#23404f"/><circle cx="200" cy="150" r="90" fill="#e8c07d"/></svg>'
CODE = '''/* A comment
   over two lines */
fn main() {
    let name = "Sara";
    for i in 0..3 {
        println!("hello {name} {i}"); // greet
    }
}
'''
MD = """# Trip to Goa

Leaving on **Friday**. See the [packing list](packing.txt) and [the map](https://example.com/map).

![The badge](badge.svg) ![Remote](https://example.com/x.png)

| Who | Seat |
|---|---|
| Alex | 12A |
| Sam | 12B |

```js
const days = 4;
```

<script>window.top.pwned = 1</script>
<img src=x onerror="window.top.pwned = 1">
"""
put("badge.svg", SVG)
put("main.rs", CODE)
put("trip.md", MD)
put("packing.txt", "Towel\nHat\nSun cream\n")
put("page.html", "<h1>Hello</h1><script>window.top.pwned = 1</script>\n")
put("spending.csv", 'date,shop,amount,note\n2026-12-01,"Fresh, Fruit & Co",1240.50,apples\n2026-12-02,Bakery,80,"said ""warm"" bread"\n2026-12-03,Petrol,3100,\n')
put("empty.txt", "")
put("old-windows.txt", "Caf\u00e9 menu\r\n".encode("cp1252"))
put("wide.txt", "Gr\u00fc\u00dfe\n".encode("utf-16"))
put("LICENSE", "MIT License\n\nDo what you like.\n")
put("firmware.bin", bytes(range(256)) * 16)
put("broken.jpg", "not a picture")
put("broken.mp4", "not a video")
put("broken.zip", "not a zip")

inner = io.BytesIO()
with zipfile.ZipFile(inner, "w") as z:
    z.writestr("deep.txt", "deep\n")
with zipfile.ZipFile(os.path.join(out, "holiday.zip"), "w", zipfile.ZIP_DEFLATED) as z:
    z.comment = b"packed by Sam"
    z.writestr("read me first.txt", "Hello from inside the zip.\n" * 40)
    z.writestr("Photos/badge.svg", SVG)
    z.writestr("Photos/2026/list.csv", "a,b\n1,2\n")
    z.writestr("Photos/2026/notes.md", "# Inside\n\nIt works.\n")
    z.writestr("docs/manual.pdf", pdf([["Small manual"]]))
    z.writestr("docs/caf\u00e9.txt", "caf\u00e9\n")
    z.writestr("../../escape.txt", "outside?\n")
    z.writestr("old.zip", inner.getvalue())
    z.writestr("Empty folder/", "")
    with z.open(zipfile.ZipInfo("big-sizes.txt"), "w", force_zip64=True) as f:
        f.write(b"zip64 sizes\n")
# A locked file: the flag is what a reader sees first (bit 1 in both headers).
p = os.path.join(out, "locked.zip")
with zipfile.ZipFile(p, "w") as z:
    z.writestr("secret.txt", "hidden\n")
d = bytearray(open(p, "rb").read())
d[6] |= 1
d[d.index(b"PK\x01\x02") + 8] |= 1
open(p, "wb").write(d)
with zipfile.ZipFile(os.path.join(out, "many.zip"), "w") as z:
    for i in range(70000):
        z.writestr(f"f/{i}.txt", b"")
with zipfile.ZipFile(os.path.join(out, "nothing.zip"), "w"):
    pass
put("server.log", "".join(f"2026-12-22 10:{i // 60 % 60:02}:{i % 60:02} INFO request {i} served in 3 ms\n" for i in range(60000)))
