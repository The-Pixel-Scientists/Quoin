// SPDX-License-Identifier: MIT-0
//
// Quoin's template kit. Every template carries this file, unchanged, beside
// its own lib.typ, so a document made from it compiles with plain Typst too.
//
// A document fills a template's slots with markers. `#slot("summary")` on a
// line of its own starts the slot called "summary", and everything up to the
// next marker goes into it. The template takes the document apart at the
// markers with `pour`, then lays each slot out with `put`.

/// Starts a slot. What follows, up to the next marker, fills it.
#let slot(name) = metadata((quoin: "slot", name: name))

#let _is-marker(it) = {
  it.func() == metadata and type(it.value) == dictionary and it.value.at("quoin", default: none) == "slot"
}
#let _sequence = [a *b*].func()
#let _styled = { set text(red); [a] }.func()
#let _is-space(it) = it == [ ] or it.func() in (parbreak, linebreak)

/// The document as a flat list of pieces with the markers at the top. A set
/// or show rule in the document wraps all that follows it, markers too, so
/// each stretch between two markers is wrapped in the rule on its own. One
/// that is in a slot (`inside`) ends with it: pages turned on their side in
/// the main part say nothing of a panel that is laid out after it.
#let _pieces(body, inside: false) = {
  if body.func() == _sequence {
    let out = ()
    for child in body.children {
      let pieces = _pieces(child, inside: inside)
      inside = inside or pieces.any(_is-marker)
      out += pieces
    }
    return out
  }
  if body.func() != _styled { return (body,) }
  let out = ()
  let run = ()
  let ended = false
  let wrapped(run, ended) = if run.len() == 0 { () } else if ended { run } else { (_styled(run.join(), body.styles),) }
  for piece in _pieces(body.child, inside: inside) {
    if _is-marker(piece) {
      out += wrapped(run, ended)
      run = ()
      ended = inside
      out.push(piece)
    } else { run.push(piece) }
  }
  out + wrapped(run, ended)
}

#let _trim(pieces) = {
  let from = pieces.position(p => not _is-space(p))
  if from == none { return () }
  let to = pieces.len() - pieces.rev().position(p => not _is-space(p))
  pieces.slice(from, to)
}

/// Whether this is Quoin's page preview, which shows where empty slots are.
/// They are left out of every export.
#let previewing = sys.inputs.at("quoin", default: none) == "preview"

/// Says what to write in a paragraph of a new document, such as
/// `#prompt[Say why you are writing.]`, or in a heading, `#prompt(level: 1)[First
/// story]`, or in a paragraph in one of the template's styles,
/// `#prompt(style: note)[What to watch for.]`, or in a numbered item,
/// `#prompt(item: true)[What has to be done.]`. Quoin puts what is typed there in its place. Like the names of
/// empty slots it is only in the preview, and left out of every export.
#let prompt(level: none, style: none, item: false, body) = if previewing {
  let words = text(fill: rgb("#6b6b6b"), body)
  if style != none { style(words) } else if item { enum.item(words) } else if level == none { words } else { heading(level: level, outlined: false, words) }
}

/// Takes a document apart into the slots `manifest` (the template's
/// typst.toml) declares. Anything before the first marker, and any slot the
/// template does not have, goes into the main slot, so no words are lost.
#let pour(body, manifest) = {
  let declared = manifest.tool.quoin.slots
  let main = declared.find(s => s.at("main", default: false)).name
  let names = declared.map(s => s.name)
  let found = (:)
  let now = main
  for piece in _pieces(body) {
    if _is-marker(piece) {
      now = if piece.value.name in names { piece.value.name } else { main }
    } else {
      found.insert(now, found.at(now, default: ()) + (piece,))
    }
  }
  let slots = (:)
  for s in declared {
    let pieces = _trim(found.at(s.name, default: ()))
    slots.insert(s.name, (
      content: if pieces.len() > 0 { pieces.join() },
      label: s.at("label", default: s.name),
      hint: s.at("hint", default: ""),
    ))
  }
  slots
}

/// What a slot holds, or `none` when it is empty.
#let held(slots, name) = slots.at(name).content

/// Whether a slot takes up room: it holds something, or this is the preview.
/// Ask this before drawing a panel, rule or heading around a slot.
#let shows(slots, name) = held(slots, name) != none or previewing

/// A slot's content. An empty one shows its name and hint in the preview,
/// and nothing anywhere else. The link there tells Quoin which slot was
/// clicked. The box grows with the page, so a poster's can be read too.
#let put(slots, name) = {
  let s = slots.at(name)
  if s.content != none { return s.content }
  if not previewing { return none }
  context {
    let by = if type(page.width) == length { calc.max(1, page.width / 210mm) } else { 1 }
    link("quoin:slot/" + name, box(
      stroke: (paint: rgb("#6b6b6b"), thickness: 0.6pt * by, dash: "dashed"),
      fill: white,
      radius: 2pt * by,
      inset: (x: 5pt * by, y: 3.5pt * by),
      text(
        font: "Source Sans 3",
        size: 9pt * by,
        weight: "regular",
        style: "normal",
        fill: rgb("#595959"),
        [*#s.label*#if s.hint != "" [: #s.hint]],
      ),
    ))
  }
}

/// Lays a document out on pages with `pages`, or as one plain run of text
/// with `flow` where there are no pages: a web page and LaTeX. Word lays its
/// pages out itself. `word` says what goes where on them, with page breaks,
/// `v`, `align` and the three helpers after this one. Without it Word has the
/// plain run of text.
#let lay-out(pages: none, flow: none, word: none) = context {
  if target() != "html" { pages } else if word != none and sys.inputs.at("quoin", default: none) == "word" { word } else { flow }
}

#let _line(line) = {
  let line = stroke(line)
  str(line.thickness.pt()) + " " + line.paint.to-hex()
}

// Only where it is shown, as Typst has no `html` where there are pages.
#let _said(name, attrs: (:), ..body) = context std.html.elem(name, attrs: attrs, ..body)

/// For `word`: parts next to each other, each as wide as its share in
/// `widths`. A part is what it holds, or a dictionary of that as `body` with
/// a `fill`, a line over it (`top`), one round it (`frame`) or an `align`
/// (`horizon` or `bottom`). With `page: true` they are as high as the page.
#let in-a-row(widths, gutter: 0mm, page: false, ..parts) = {
  let part(it) = {
    let it = if type(it) == dictionary { it } else { (body: it) }
    let look = (:)
    if "fill" in it { look.insert("data-fill", it.fill.to-hex()) }
    if "top" in it { look.insert("data-top", _line(it.top)) }
    if "frame" in it { look.insert("data-frame", _line(it.frame)) }
    if "align" in it { look.insert("data-down", repr(it.align)) }
    _said("div", attrs: look, it.body)
  }
  let look = (class: "quoin-row", data-shares: widths.map(str).join(" "), data-gutter: str(gutter.pt()))
  if page { look.insert("data-high", "page") }
  _said("div", attrs: look, parts.pos().map(part).join())
}

/// For `word`: a line across the text, or under the heading `it`.
#let line-across(line) = _said("hr", attrs: (data-line: _line(line)))
#let line-under(line, it) = _said("div", attrs: (class: "quoin-under", data-line: _line(line)), it)

/// For `word`: a new page, from where the pages count from `from` again, with
/// their numbers as in `numbering`.
#let new-pages(numbering, from: 1) = _said("div", attrs: (class: "q-count-in any " + str(from) + " " + numbering))

/// Page settings from a template's look.toml, for `set page(..sheet(look))`.
#let sheet(look) = (
  paper: look.page.paper,
  margin: (
    top: look.page.top * 1mm,
    bottom: look.page.bottom * 1mm,
    left: look.page.left * 1mm,
    right: look.page.right * 1mm,
  ),
)

/// A colour from look.toml, by name.
#let colour(look, name) = rgb(look.colours.at(name))

/// Column widths for `parts` of the page's grid, such as `(2, 1)` for two
/// thirds and one third, each a whole number of the grid's columns. Use it
/// with `column-gutter: gutter(look)`.
#let gutter(look) = look.grid.gutter * 1mm
#let spans(look, ..parts) = {
  let total = parts.pos().sum()
  let count = look.grid.columns
  let ends = ()
  let sofar = 0
  for p in parts.pos() {
    sofar += p
    ends.push(calc.round(count * sofar / total))
  }
  let widths = ()
  let start = 0
  for end in ends {
    let n = calc.max(1, end - start)
    widths.push((100% + gutter(look)) * n / count - gutter(look))
    start = end
  }
  widths
}

/// Type, colours and spacing from look.toml, for `show: dress.with(look)`.
#let dress(look, body) = {
  let size = look.fonts.size * 1pt
  let step(n) = size * calc.pow(look.fonts.scale, n)
  let heads = (look.fonts.headings, "Source Sans 3", "Libertinus Serif")
  set text(font: (look.fonts.body, "Source Serif 4", "Libertinus Serif"), size: size, fill: colour(look, "text"))
  set par(leading: look.fonts.leading * 1em, spacing: look.fonts.leading * 1em + 0.55em, justify: look.fonts.justify)
  show title: set text(font: heads, size: step(4.5), weight: "bold", fill: colour(look, "headings"))
  show title: set par(leading: 0.4em, justify: false)
  show title: set block(above: 0pt, below: 0.6em)
  show heading: set text(font: heads, weight: "bold", fill: colour(look, "headings"))
  show heading: set par(justify: false)
  show heading: set block(above: 1.7em, below: 0.8em)
  show heading.where(level: 1): set text(size: step(2.2))
  show heading.where(level: 2): set text(size: step(1))
  show heading.where(level: 3): set text(size: step(0))
  show link: set text(fill: colour(look, "accent"))
  show link: it => if type(it.dest) == str { underline(it) } else { it }
  show figure.caption: set text(font: heads, size: 0.88em)
  show figure: set block(above: 1.6em, below: 1.6em)
  // A long table goes on over the pages, and a short one stays whole.
  show figure.where(kind: table): it => context {
    set block(breakable: measure(width: 75% * page.width / page.columns, it).height > page.height / 2)
    it
  }
  set figure(gap: 0.9em)
  set table(stroke: (x, y) => (top: if y <= 1 { 0.7pt + colour(look, "headings") }, bottom: 0.4pt + colour(look, "rule")), inset: (x: 0.6em, y: 0.5em))
  // A table stands in the middle of the page, and its words at the left.
  show table.cell: set align(start)
  show table: it => if it.children.any(c => c.func() == table.header) {
    show table.cell.where(y: 0): set text(font: heads, weight: "bold")
    it
  } else {
    it
  }
  set list(marker: ([•], [–]))
  body
}

#let _names = ("abstract", "summary", "points", "ask", "present", "actions", "dates", "contact", "figures", "tables", "acknowledgements", "keywords")
#let _words = (
  en: ("Abstract", "Summary", "Key points", "What is needed", "Present", "Actions", "Dates", "Get in touch", "List of figures", "List of tables", "Acknowledgements", "Keywords:"),
  en-us: ("Abstract", "Summary", "Key points", "What is needed", "Present", "Actions", "Dates", "Get in touch", "List of figures", "List of tables", "Acknowledgments", "Keywords:"),
  ar: ("ملخص", "موجز", "النقاط الرئيسية", "المطلوب", "الحاضرون", "الإجراءات", "المواعيد", "اتصل بنا", "قائمة الأشكال", "قائمة الجداول", "شكر وتقدير", "الكلمات المفتاحية:"),
  bg: ("Резюме", "Обобщение", "Основни точки", "Какво е необходимо", "Присъстващи", "Действия", "Дати", "Контакти", "Списък на фигурите", "Списък на таблиците", "Благодарности", "Ключови думи:"),
  ca: ("Resum", "Resum", "Punts clau", "Què cal", "Assistents", "Accions", "Dates", "Contacte", "Índex de figures", "Índex de taules", "Agraïments", "Paraules clau:"),
  cs: ("Abstrakt", "Shrnutí", "Hlavní body", "Co je potřeba", "Přítomni", "Úkoly", "Termíny", "Kontakt", "Seznam obrázků", "Seznam tabulek", "Poděkování", "Klíčová slova:"),
  cy: ("Crynodeb", "Crynodeb", "Prif bwyntiau", "Beth sydd ei angen", "Yn bresennol", "Camau gweithredu", "Dyddiadau", "Cysylltu", "Rhestr ffigurau", "Rhestr tablau", "Diolchiadau", "Geiriau allweddol:"),
  da: ("Resumé", "Sammenfatning", "Hovedpunkter", "Hvad der er brug for", "Til stede", "Opgaver", "Datoer", "Kontakt", "Figurliste", "Tabelliste", "Tak", "Nøgleord:"),
  de: ("Zusammenfassung", "Zusammenfassung", "Das Wichtigste", "Was gebraucht wird", "Anwesend", "Aufgaben", "Termine", "Kontakt", "Abbildungsverzeichnis", "Tabellenverzeichnis", "Danksagung", "Schlagwörter:"),
  el: ("Περίληψη", "Σύνοψη", "Βασικά σημεία", "Τι χρειάζεται", "Παρόντες", "Ενέργειες", "Ημερομηνίες", "Επικοινωνία", "Κατάλογος σχημάτων", "Κατάλογος πινάκων", "Ευχαριστίες", "Λέξεις-κλειδιά:"),
  es: ("Resumen", "Resumen", "Puntos clave", "Qué se necesita", "Asistentes", "Acciones", "Fechas", "Contacto", "Índice de figuras", "Índice de tablas", "Agradecimientos", "Palabras clave:"),
  et: ("Kokkuvõte", "Kokkuvõte", "Põhipunktid", "Mida on vaja", "Kohal", "Ülesanded", "Kuupäevad", "Kontakt", "Jooniste loetelu", "Tabelite loetelu", "Tänuavaldused", "Märksõnad:"),
  eu: ("Laburpena", "Laburpena", "Puntu nagusiak", "Behar dena", "Bertaratuak", "Ekintzak", "Datak", "Harremanetarako", "Irudien zerrenda", "Taulen zerrenda", "Eskerrak", "Gako-hitzak:"),
  fa: ("چکیده", "خلاصه", "نکات کلیدی", "آنچه لازم است", "حاضران", "اقدامات", "تاریخ‌ها", "تماس با ما", "فهرست شکل‌ها", "فهرست جدول‌ها", "سپاسگزاری", "کلیدواژه‌ها:"),
  fi: ("Tiivistelmä", "Yhteenveto", "Pääkohdat", "Mitä tarvitaan", "Läsnä", "Tehtävät", "Päivämäärät", "Ota yhteyttä", "Kuvaluettelo", "Taulukkoluettelo", "Kiitokset", "Avainsanat:"),
  fr: ("Résumé", "Synthèse", "Points clés", "Ce qui est attendu", "Présents", "Actions", "Dates", "Contact", "Table des figures", "Liste des tableaux", "Remerciements", "Mots-clés\u{a0}:"),
  ga: ("Achoimre", "Achoimre", "Príomhphointí", "Cad atá de dhíth", "I láthair", "Gníomhartha", "Dátaí", "Déan teagmháil", "Liosta léaráidí", "Liosta táblaí", "Buíochas", "Eochairfhocail:"),
  gd: ("Geàrr-chunntas", "Geàrr-chunntas", "Prìomh phuingean", "Na tha a dhìth", "An làthair", "Gnìomhan", "Cinn-là", "Cuir fios", "Liosta dhealbhan", "Liosta chlàran", "Taing", "Prìomh fhaclan:"),
  gl: ("Resumo", "Resumo", "Puntos clave", "Que se necesita", "Asistentes", "Accións", "Datas", "Contacto", "Índice de figuras", "Índice de táboas", "Agradecementos", "Palabras clave:"),
  he: ("תקציר", "סיכום", "עיקרי הדברים", "מה נדרש", "נוכחים", "משימות", "תאריכים", "יצירת קשר", "רשימת האיורים", "רשימת הטבלאות", "תודות", "מילות מפתח:"),
  hi: ("सारांश", "सारांश", "मुख्य बिंदु", "क्या चाहिए", "उपस्थित", "कार्य", "तिथियाँ", "संपर्क करें", "चित्रों की सूची", "तालिकाओं की सूची", "आभार", "मुख्य शब्द:"),
  hr: ("Sažetak", "Sažetak", "Ključne točke", "Što je potrebno", "Prisutni", "Zadaci", "Datumi", "Kontakt", "Popis slika", "Popis tablica", "Zahvale", "Ključne riječi:"),
  hu: ("Kivonat", "Összefoglalás", "Főbb pontok", "Mire van szükség", "Jelen vannak", "Teendők", "Időpontok", "Kapcsolat", "Ábrák jegyzéke", "Táblázatok jegyzéke", "Köszönetnyilvánítás", "Kulcsszavak:"),
  id: ("Abstrak", "Ringkasan", "Poin utama", "Yang diperlukan", "Hadir", "Tindak lanjut", "Tanggal penting", "Hubungi kami", "Daftar gambar", "Daftar tabel", "Ucapan terima kasih", "Kata kunci:"),
  is: ("Útdráttur", "Samantekt", "Helstu atriði", "Hvað þarf", "Viðstödd", "Aðgerðir", "Dagsetningar", "Hafðu samband", "Myndaskrá", "Töfluskrá", "Þakkir", "Lykilorð:"),
  it: ("Sommario", "Sintesi", "Punti chiave", "Che cosa serve", "Presenti", "Azioni", "Date", "Contatti", "Elenco delle figure", "Elenco delle tabelle", "Ringraziamenti", "Parole chiave:"),
  ja: ("概要", "要約", "要点", "必要なこと", "出席者", "対応事項", "日程", "お問い合わせ", "図目次", "表目次", "謝辞", "キーワード："),
  ko: ("초록", "요약", "핵심 사항", "필요한 사항", "참석자", "조치 사항", "일정", "문의", "그림 차례", "표 차례", "감사의 글", "주제어:"),
  lt: ("Santrauka", "Santrauka", "Svarbiausia", "Ko reikia", "Dalyvavo", "Užduotys", "Datos", "Kontaktai", "Paveikslų sąrašas", "Lentelių sąrašas", "Padėka", "Raktiniai žodžiai:"),
  lv: ("Anotācija", "Kopsavilkums", "Galvenie punkti", "Kas nepieciešams", "Klātesošie", "Uzdevumi", "Datumi", "Saziņa", "Attēlu saraksts", "Tabulu saraksts", "Pateicības", "Atslēgvārdi:"),
  nb: ("Sammendrag", "Sammendrag", "Hovedpunkter", "Hva som trengs", "Til stede", "Oppgaver", "Datoer", "Kontakt", "Figurliste", "Tabelliste", "Takk", "Nøkkelord:"),
  nl: ("Samenvatting", "Samenvatting", "Kernpunten", "Wat er nodig is", "Aanwezig", "Actiepunten", "Data", "Contact", "Lijst van figuren", "Lijst van tabellen", "Dankwoord", "Trefwoorden:"),
  nn: ("Samandrag", "Samandrag", "Hovudpunkt", "Kva som trengst", "Til stades", "Oppgåver", "Datoar", "Kontakt", "Figurliste", "Tabelliste", "Takk", "Nøkkelord:"),
  pl: ("Streszczenie", "Podsumowanie", "Najważniejsze punkty", "Co jest potrzebne", "Obecni", "Zadania", "Terminy", "Kontakt", "Spis rysunków", "Spis tabel", "Podziękowania", "Słowa kluczowe:"),
  pt: ("Resumo", "Síntese", "Pontos principais", "O que é necessário", "Presentes", "Ações", "Datas", "Contactos", "Lista de figuras", "Lista de tabelas", "Agradecimentos", "Palavras-chave:"),
  pt-br: ("Resumo", "Síntese", "Pontos principais", "O que é necessário", "Presentes", "Ações", "Datas", "Contato", "Lista de figuras", "Lista de tabelas", "Agradecimentos", "Palavras-chave:"),
  ro: ("Rezumat", "Sinteză", "Puncte cheie", "Ce este necesar", "Prezenți", "Acțiuni", "Date", "Contact", "Listă de figuri", "Listă de tabele", "Mulțumiri", "Cuvinte-cheie:"),
  ru: ("Аннотация", "Краткое содержание", "Главное", "Что требуется", "Присутствовали", "Задачи", "Даты", "Контакты", "Список иллюстраций", "Список таблиц", "Благодарности", "Ключевые слова:"),
  sk: ("Abstrakt", "Zhrnutie", "Hlavné body", "Čo je potrebné", "Prítomní", "Úlohy", "Termíny", "Kontakt", "Zoznam obrázkov", "Zoznam tabuliek", "Poďakovanie", "Kľúčové slová:"),
  sl: ("Povzetek", "Povzetek", "Ključne točke", "Kaj je potrebno", "Prisotni", "Naloge", "Datumi", "Kontakt", "Seznam slik", "Seznam tabel", "Zahvala", "Ključne besede:"),
  sq: ("Abstrakt", "Përmbledhje", "Pikat kryesore", "Çfarë nevojitet", "Të pranishëm", "Veprimet", "Datat", "Na kontaktoni", "Lista e figurave", "Lista e tabelave", "Falënderime", "Fjalë kyçe:"),
  sr: ("Сажетак", "Резиме", "Кључне тачке", "Шта је потребно", "Присутни", "Задаци", "Датуми", "Контакт", "Списак слика", "Списак табела", "Захвалност", "Кључне речи:"),
  sv: ("Sammanfattning", "Sammanfattning", "Huvudpunkter", "Vad som behövs", "Närvarande", "Åtgärder", "Datum", "Kontakt", "Figurförteckning", "Tabellförteckning", "Tack", "Nyckelord:"),
  tr: ("Özet", "Özet", "Önemli noktalar", "Ne gerekiyor", "Katılanlar", "Yapılacaklar", "Tarihler", "İletişim", "Şekil listesi", "Tablo listesi", "Teşekkür", "Anahtar kelimeler:"),
  uk: ("Анотація", "Короткий зміст", "Головне", "Що потрібно", "Присутні", "Завдання", "Дати", "Контакти", "Перелік ілюстрацій", "Перелік таблиць", "Подяки", "Ключові слова:"),
  ur: ("ملخص", "خلاصہ", "اہم نکات", "کیا درکار ہے", "حاضرین", "اقدامات", "تاریخیں", "رابطہ کریں", "فہرست اشکال", "فہرست جداول", "اظہار تشکر", "کلیدی الفاظ:"),
  vi: ("Tóm tắt", "Tóm tắt", "Điểm chính", "Những gì cần thiết", "Có mặt", "Việc cần làm", "Ngày quan trọng", "Liên hệ", "Danh sách hình", "Danh sách bảng", "Lời cảm ơn", "Từ khóa:"),
  zh: ("摘要", "概要", "要点", "所需事项", "出席人员", "行动事项", "日期", "联系我们", "插图目录", "表格目录", "致谢", "关键词："),
  zh-tw: ("摘要", "概要", "重點", "所需事項", "出席人員", "行動事項", "日期", "聯絡我們", "圖目錄", "表目錄", "致謝", "關鍵詞："),
)

/// The words a template prints over a slot, or before it, by the slot's name:
/// in the document's language, or in English where the kit has no others. It
/// needs `context`, which goes round the whole heading so that a PDF knows it.
#let said(name) = {
  let region = if text.region == none { "" } else { lower(text.region) }
  // Hong Kong and Macau write Chinese as Taiwan does.
  if region in ("hk", "mo") { region = "tw" }
  let lang = if text.lang == "no" { "nb" } else { text.lang }
  let words = _words.at(lang + "-" + region, default: _words.at(lang, default: _words.en))
  words.at(_names.position(n => n == name))
}
