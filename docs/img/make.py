import os, sys
OUT = sys.argv[1]
INK, MUTED = "#1f2933", "#5f6b7a"
BLUE, BLUEF = "#2f6fde", "#e8f0fe"
GREEN, GREENF = "#1a7f5a", "#e3f5ec"
AMBER, AMBERF = "#b76e00", "#fdf1dc"
RED, REDF = "#c0392b", "#fde8e6"
GREY, GREYF = "#9aa5b1", "#f3f5f7"
SANS = "-apple-system,BlinkMacSystemFont,'Segoe UI',Helvetica,Arial,sans-serif"
MONO = "ui-monospace,SFMono-Regular,Menlo,Consolas,monospace"

def esc(s): return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")

class Svg:
    def __init__(self, w, h):
        self.w, self.h, self.b = w, h, []
    def rect(self, x, y, w, h, stroke=GREY, fill="#ffffff", r=8, sw=1.5, dash=None):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        self.b.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}"{d}/>')
    def text(self, x, y, s, size=14, color=INK, weight=400, anchor="start", mono=False, italic=False):
        fam = MONO if mono else SANS
        it = ' font-style="italic"' if italic else ""
        self.b.append(f'<text x="{x}" y="{y}" font-family="{fam}" font-size="{size}" fill="{color}" font-weight="{weight}" text-anchor="{anchor}"{it} xml:space="preserve">{esc(s)}</text>')
    def lines(self, x, y, ls, size=12.5, color=INK, mono=True, gap=None, **kw):
        gap = gap or size * 1.45
        for i, l in enumerate(ls):
            self.text(x, y + i * gap, l, size=size, color=color, mono=mono, **kw)
    def box(self, x, y, w, h, label, stroke=GREY, fill="#ffffff", size=14, weight=600, sub=None, mono=False):
        self.rect(x, y, w, h, stroke, fill)
        if sub:
            self.text(x + w / 2, y + h / 2 - 3, label, size=size, weight=weight, anchor="middle", mono=mono)
            self.text(x + w / 2, y + h / 2 + 15, sub, size=11.5, color=MUTED, anchor="middle")
        else:
            self.text(x + w / 2, y + h / 2 + size * 0.36, label, size=size, weight=weight, anchor="middle", mono=mono)
    def arrow(self, x1, y1, x2, y2, color=MUTED, dash=None, sw=1.8):
        d = f' stroke-dasharray="{dash}"' if dash else ""
        m = {MUTED: "am", BLUE: "ab", GREEN: "ag", RED: "ar", AMBER: "aa"}[color]
        self.b.append(f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{color}" stroke-width="{sw}"{d} marker-end="url(#{m})"/>')
    def path(self, d, color=MUTED, dash=None, sw=1.8):
        ds = f' stroke-dasharray="{dash}"' if dash else ""
        m = {MUTED: "am", BLUE: "ab", GREEN: "ag", RED: "ar", AMBER: "aa"}[color]
        self.b.append(f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{sw}"{ds} marker-end="url(#{m})"/>')
    def save(self, name):
        mk = "".join(f'<marker id="{i}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{c}"/></marker>'
                     for i, c in [("am", MUTED), ("ab", BLUE), ("ag", GREEN), ("ar", RED), ("aa", AMBER)])
        s = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {self.w} {self.h}" width="{self.w}" height="{self.h}">'
             f'<defs>{mk}</defs><rect x="0.5" y="0.5" width="{self.w-1}" height="{self.h-1}" rx="12" fill="#ffffff" stroke="#d9dee4"/>'
             + "".join(self.b) + "</svg>\n")
        open(os.path.join(OUT, name), "w").write(s)

# 1. overview -----------------------------------------------------------
s = Svg(860, 330)
s.box(30, 115, 150, 90, "The model", BLUE, BLUEF, sub="writes definitions")
s.rect(270, 40, 320, 250, GREY, GREYF)
s.text(430, 66, "caudle", size=15, weight=700, anchor="middle", mono=True)
s.box(292, 84, 276, 44, "check the write", GREEN, "#ffffff", size=13, sub=None)
s.box(292, 138, 276, 62, "database of definitions", INK, "#ffffff", size=13, sub="always type-checks; no files")
s.box(292, 210, 276, 44, "rerun the tests it affects", GREEN, "#ffffff", size=13)
s.text(430, 276, "one command, one atomic step", size=11.5, color=MUTED, anchor="middle")
s.arrow(180, 140, 268, 140, BLUE)
s.text(224, 130, "put", size=12.5, color=BLUE, anchor="middle", mono=True, weight=600)
s.arrow(268, 182, 182, 182, GREEN)
s.text(224, 200, "report", size=12.5, color=GREEN, anchor="middle", weight=600)
s.text(105, 232, "show · find · index", size=11.5, color=MUTED, anchor="middle", mono=True)
s.text(105, 248, "mv · add-param · replace", size=11.5, color=MUTED, anchor="middle", mono=True)
s.box(680, 60, 150, 64, "run", AMBER, AMBERF, sub="edited: interpreted", mono=True)
s.text(755, 140, "the rest: native", size=11.5, color=MUTED, anchor="middle")
s.box(680, 196, 150, 64, "build", AMBER, AMBERF, sub="one optimised binary", mono=True)
s.arrow(592, 110, 678, 94)
s.arrow(592, 220, 678, 228)
s.save("overview.svg")

# 2. database vs files --------------------------------------------------
s = Svg(860, 360)
s.text(215, 34, "A language for people: files", size=15, weight=700, anchor="middle")
s.text(645, 34, "Caudle: a database of definitions", size=15, weight=700, anchor="middle")
s.b.append(f'<line x1="430" y1="20" x2="430" y2="340" stroke="#d9dee4" stroke-width="1.5"/>')
# files
for i, (name, rows) in enumerate([("src/money.rs", 5), ("src/orders.rs", 7), ("src/main.rs", 3)]):
    x = 40 + i * 125
    s.rect(x, 60, 110, 150, GREY, GREYF)
    s.text(x + 55, 78, name, size=11, anchor="middle", mono=True, color=MUTED)
    for r in range(rows):
        hot = (i == 1 and r in (2, 3))
        s.rect(x + 10, 90 + r * 16, 90 - (r * 13) % 30, 9, RED if hot else GREY, REDF if hot else "#ffffff", r=2, sw=1)
s.lines(40, 240, ["To change one function the model must:", "· find the file and read around it", "· rewrite a region by line or by matching text", "· keep imports and file layout in order", "· run the build to learn whether it broke"], size=12.5, mono=False, color=MUTED)
# db
s.rect(460, 60, 370, 150, GREY, GREYF)
s.text(476, 82, "money::", size=12.5, mono=True, weight=700)
s.box(490, 92, 150, 30, "fn percent", INK, "#ffffff", size=12, weight=500, mono=True)
s.box(650, 92, 160, 30, "fn show", INK, "#ffffff", size=12, weight=500, mono=True)
s.text(490, 146, "rules::", size=12.5, mono=True, weight=700)
s.box(504, 156, 136, 30, "struct Rate", INK, "#ffffff", size=12, weight=500, mono=True)
s.box(650, 156, 160, 30, "fn total", BLUE, BLUEF, size=12, weight=600, mono=True)
s.lines(460, 240, ["To change one function the model:", "· names it: caudle show money::rules::total", "· sends the new text: caudle put", "· has no imports or files to maintain", "· is told at once whether it checks and what tests say"], size=12.5, mono=False, color=MUTED)
s.save("database.svg")

# 3. write pipeline -----------------------------------------------------
s = Svg(860, 300)
xs = [24, 166, 330, 494, 676]
ws = [118, 140, 140, 158, 160]
labs = [("put", "definitions as text"), ("check", "only what could break"), ("read back", "stored text must reparse"), ("commit", "journal rename: all or nothing"), ("tests", "only those affected")]
for (x, w, (a, b)) in zip(xs, ws, labs):
    s.box(x, 60, w, 64, a, GREEN if a != "put" else BLUE, GREENF if a != "put" else BLUEF, sub=b, mono=(a == "put"))
for i in range(4):
    s.arrow(xs[i] + ws[i], 92, xs[i + 1] - 2, 92)
s.box(166, 190, 304, 58, "refused: nothing is changed", RED, REDF, size=13, sub="every error listed, with the fix")
s.path("M236,124 L236,188", RED)
s.path("M400,124 L400,188", RED)
s.box(540, 190, 296, 58, "tests: 212 unaffected, 9 rerun: 9 pass", GREEN, GREENF, size=11.5, weight=600, mono=True)
s.path("M756,124 L756,188", GREEN)
s.text(430, 34, "One write is one atomic step. The database never holds code that does not check.", size=13.5, anchor="middle", weight=600)
s.text(430, 278, "Body edit: 1 definition checked.   Signature or struct change: its users are rechecked in the same step.", size=12, color=MUTED, anchor="middle")
s.save("write.svg")

# 4. tests --------------------------------------------------------------
s = Svg(860, 330)
s.text(430, 32, "Each passing test records the definitions it called. A write reruns only the tests it can affect.", size=13.5, anchor="middle", weight=600)
tests = [("test total_adds", True), ("test tax_rounds", True), ("test parse_date", False), ("test csv_quotes", False)]
for i, (t, hit) in enumerate(tests):
    s.box(40, 62 + i * 62, 170, 42, t, GREEN if hit else GREY, GREENF if hit else GREYF, size=12, weight=600 if hit else 500, mono=True)
    s.text(125, 62 + i * 62 + 56, "rerun" if hit else "unaffected: not run", size=11, color=GREEN if hit else MUTED, anchor="middle")
fns = {"total": (330, 70), "tax": (330, 132), "parse_date": (330, 194), "csv::parse": (330, 256), "percent": (560, 101), "fields": (560, 225)}
for n, (x, y) in fns.items():
    hot = n == "percent"
    s.box(x, y, 150, 38, "fn " + n, AMBER if hot else INK, AMBERF if hot else "#ffffff", size=12, weight=600 if hot else 500, mono=True)
s.text(635, 160, "edited by this put", size=11.5, color=AMBER, anchor="middle", weight=600)
for a, b, c in [(83, 89, True), (145, 151, True), (207, 213, False), (269, 275, False)]:
    s.arrow(210, a, 328, b, GREEN if c else MUTED)
s.arrow(480, 89, 558, 112, GREEN); s.arrow(480, 151, 558, 126, GREEN)
s.arrow(480, 213, 558, 238, MUTED); s.arrow(480, 275, 558, 250, MUTED)
s.rect(730, 70, 110, 128, GREY, GREYF)
s.lines(785, 98, ["sound because", "nothing is", "global: a", "definition can", "only depend on", "what it names"], size=11.5, mono=False, color=MUTED, anchor="middle")
s.save("tests.svg")

# 5. interpreted + compiled --------------------------------------------
s = Svg(860, 330)
s.text(430, 32, "Mixed per definition: an edit runs at once, interpreted, among native code.", size=13.5, anchor="middle", weight=600)
cols = [("right after a put", 30), ("a moment later", 310)]
for title, x in cols:
    s.rect(x, 52, 240, 220, GREY, GREYF)
    s.text(x + 120, 74, title, size=12.5, anchor="middle", weight=600, color=MUTED)
names = ["main", "parse_order", "price", "tax", "report"]
for j, (title, x) in enumerate(cols):
    for i, n in enumerate(names):
        interp = (j == 0 and n == "price")
        s.rect(x + 14, 86 + i * 35, 212, 27, AMBER if interp else GREEN, AMBERF if interp else GREENF, r=5)
        s.text(x + 24, 104 + i * 35, "fn " + n, size=12, mono=True)
        s.text(x + 216, 104 + i * 35, "interpreted" if interp else "native", size=11, color=AMBER if interp else GREEN, anchor="end", weight=600)
s.arrow(272, 162, 308, 162)
s.text(290, 150, "", size=10)
s.text(150, 294, "caudle run: 13 ms after the edit", size=11.5, color=MUTED, anchor="middle")
s.text(430, 294, "background compile of one definition", size=11.5, color=MUTED, anchor="middle")
s.box(610, 86, 220, 64, "caudle build", AMBER, AMBERF, sub="whole program, optimised C", mono=True)
s.arrow(552, 118, 608, 118)
s.box(610, 190, 220, 64, "one runtime (rt.c)", INK, "#ffffff", size=13, sub="same results in every mode")
s.text(720, 294, "tests require identical output", size=11.5, color=MUTED, anchor="middle")
s.save("run.svg")

# 6. renderings ---------------------------------------------------------
s = Svg(860, 350)
s.text(430, 30, "One stored definition, printed three ways. Two of them are also valid input.", size=13.5, anchor="middle", weight=600)
s.box(330, 48, 200, 44, "definition #f12", INK, GREYF, size=13, mono=True)
panels = [
 (20, "caudle show", "short form: what the model reads and writes", BLUE, BLUEF,
  ["fn money(cents: int) -> text {", "  let c: int = cents % 100", "  return \"$\" + str(cents / 100)", "    + \".\" + str(c)", "}"]),
 (300, "caudle show --stored", "explicit form: every operation named", GREEN, GREENF,
  ["fn money(cents: int) -> text {", "  let c: int = cents % 100", "  return @text_concat(@text_concat(", "    \"$\", @int_to_text(cents / 100)),", "    ...)", "}"]),
 (580, "caudle view", "reading view for people (output only)", AMBER, AMBERF,
  ["def money(cents: int) -> str:", "    c = cents % 100", "    return \"$\" + str(cents // 100)", "        + \".\" + str(c)"]),
]
for x, cmd, sub, c, f, code in panels:
    s.rect(x, 140, 260, 170, c, f)
    s.text(x + 14, 164, cmd, size=13, weight=700, mono=True, color=c)
    s.text(x + 14, 182, sub, size=11, color=MUTED)
    s.rect(x + 10, 194, 240, 106, "#d9dee4", "#ffffff", r=5, sw=1)
    s.lines(x + 18, 214, code, size=10.6)
    s.arrow(430 if x == 300 else (400 if x < 300 else 460), 92, x + 130, 138, c)
s.text(430, 334, "Names are stored as ids, so a rename rewrites one definition however many use it.", size=12, color=MUTED, anchor="middle")
s.save("renderings.svg")

# 7. values -------------------------------------------------------------
s = Svg(860, 330)
s.text(215, 34, "Most languages: names share one object", size=14.5, weight=700, anchor="middle")
s.text(645, 34, "Caudle: every value is its own", size=14.5, weight=700, anchor="middle")
s.b.append(f'<line x1="430" y1="20" x2="430" y2="310" stroke="#d9dee4" stroke-width="1.5"/>')
s.lines(40, 70, ["a = [1, 2, 3]", "b = a", "b.append(4)      # a changed too"], size=12.5)
s.box(60, 150, 70, 36, "a", INK, "#ffffff", mono=True); s.box(60, 210, 70, 36, "b", INK, "#ffffff", mono=True)
s.box(240, 178, 150, 40, "[1, 2, 3, 4]", RED, REDF, size=13, mono=True)
s.arrow(130, 168, 238, 190, RED); s.arrow(130, 228, 238, 206, RED)
s.lines(40, 278, ["Any call may change anything reachable.", "Needs a collector, or a borrow checker."], size=12, mono=False, color=MUTED)
s.lines(470, 70, ["var a = [1, 2, 3]", "var b = a", "push(b, 4)       // a is still [1, 2, 3]"], size=12.5)
s.box(490, 150, 70, 36, "a", INK, "#ffffff", mono=True); s.box(490, 210, 70, 36, "b", INK, "#ffffff", mono=True)
s.box(650, 148, 170, 40, "[1, 2, 3]", GREEN, GREENF, size=13, mono=True)
s.box(650, 208, 170, 40, "[1, 2, 3, 4]", GREEN, GREENF, size=13, mono=True)
s.arrow(560, 168, 648, 168, GREEN); s.arrow(560, 228, 648, 228, GREEN)
s.lines(470, 278, ["Shared until changed, so the copy is free until then.", "Only a parameter declared mut changes the caller's value."], size=12, mono=False, color=MUTED)
s.save("values.svg")

# 8. add-param ----------------------------------------------------------
s = Svg(860, 290)
s.text(430, 30, "caudle add-param 'zone: text' format_time --from Request.zone", size=13.5, anchor="middle", weight=700, mono=True)
chain = [("main()", GREY, GREYF, ["unchanged"]), ("handle(req: Request)", GREEN, GREENF, ["has a Request:", "passes req.zone"]), ("render(o)", AMBER, AMBERF, ["gains zone: text,", "passes it on"]), ("line(o)", AMBER, AMBERF, ["gains zone: text,", "passes it on"]), ("format_time(t)", BLUE, BLUEF, ["gains zone: text"])]
x = 24
for i, (n, c, f, note) in enumerate(chain):
    w = 140 if i != 1 else 176
    s.box(x, 120, w, 46, n, c, f, size=11.5, weight=600, mono=True)
    s.lines(x + w / 2, 188, note, size=11.5, mono=False, color=MUTED, anchor="middle")
    if i < 4: s.arrow(x + w, 143, x + w + 14, 143)
    x += w + 16
s.path("M756,118 C756,62 268,62 268,116", BLUE, dash="5 4")
s.text(512, 66, "threaded up every chain of callers until one has the value", size=12, color=BLUE, anchor="middle")
s.text(430, 258, "One checked write. On a 3,687-definition system: 821 functions and 1,703 calls changed in 0.2 s.", size=12.5, color=MUTED, anchor="middle")
s.save("addparam.svg")
print("done")
