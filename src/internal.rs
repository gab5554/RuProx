//! Pagine interne `ruprox://`. Le azioni sono collegamenti `ruprox://do/...` accettati solo da qui.
use crate::engine::LIVE;
use crate::store::{self, Entry};
use crate::{ext, profiles, shield, theme, update};

pub const HOME: &str = "ruprox://home/";
/// Una sola scala di grigi per tema e un accento.
const CSS: &str = "
body{margin:0;background:var(--page);color:var(--ink);font:14px/20px 'Segoe UI'}
a{color:var(--ink);text-decoration:none}
h1{font-size:24px;line-height:32px;font-weight:600;margin:0 0 24px}
h2{font-size:16px;line-height:24px;font-weight:600;margin:0 0 8px}
p{margin:0}
.dim{color:var(--dim)}
input{font:14px 'Segoe UI';color:var(--ink);background:var(--card);border:1px solid var(--line);border-radius:8px;padding:8px 12px;height:36px;box-sizing:border-box}
.btn{display:inline-block;font:14px/20px 'Segoe UI';color:var(--ink);background:var(--raised);border:0;border-radius:8px;padding:8px 16px;cursor:pointer;white-space:nowrap}
.main{background:var(--acc);color:var(--on)}
.shell{display:flex;min-height:100vh}
.side{width:240px;flex:none;box-sizing:border-box;padding:32px 16px}
.side b{display:block;font-size:14px;font-weight:600;padding:0 12px;margin-bottom:16px}
.side a{display:block;padding:7px 12px;border-radius:8px;color:var(--dim);margin-bottom:2px}
.side a.on{background:var(--raised);color:var(--ink)}
.body{flex:1;min-width:0;padding:32px 40px 64px 24px;max-width:960px}
.card{background:var(--card);border:1px solid var(--line);border-radius:12px;margin-bottom:32px}
.row{display:flex;align-items:center;gap:24px;padding:12px 20px;min-height:36px;border-top:1px solid var(--line)}
.row:first-child{border-top:0}
.row>div:first-child{flex:1;min-width:0}
.row p{color:var(--mute);font-size:13px}
.seg{display:flex;background:var(--raised);border-radius:8px;padding:2px;flex:none}
.seg a{padding:6px 12px;border-radius:6px;color:var(--dim);white-space:nowrap}
.seg a.on{background:var(--card);color:var(--ink)}
.sw{display:block;flex:none;width:40px;height:24px;border-radius:12px;background:var(--raised);box-sizing:border-box;padding:4px}
.sw i{display:block;width:16px;height:16px;border-radius:8px;background:var(--mute)}
.sw.on{background:var(--acc)}
.sw.on i{background:var(--on);margin-left:16px}
.top{display:flex;align-items:center;margin-bottom:24px;gap:16px}
.top h1{margin:0;flex:1}
.item{display:flex;align-items:center;gap:16px;padding:8px 20px;border-top:1px solid var(--line)}
.item:first-child{border-top:0}
.fav{flex:none;box-sizing:border-box;width:32px;height:32px;border-radius:8px;font-style:normal;font-weight:600;line-height:32px;text-align:center;background:var(--raised);color:var(--acc)}
img.fav{padding:6px;background:#fff;object-fit:contain}
img.pale{background:#24262a}
.item .fav{width:24px;height:24px;line-height:24px;font-size:13px;border-radius:6px}.item img.fav{padding:4px}
.item a.t{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.item span{color:var(--mute);font-size:13px;white-space:nowrap}
.item .x{color:var(--mute);font-size:13px}
.item .x:hover{color:var(--ink)}
.run{position:relative}.run i{position:absolute;left:0;bottom:0;height:2px;background:var(--acc)}
a.btn:hover,button.btn:hover{filter:brightness(.95)}
.side a:hover{color:var(--ink)}
a:focus-visible,input:focus-visible,button:focus-visible{outline:2px solid var(--acc);outline-offset:1px}
.t[href]:hover{text-decoration:underline}
.empty{padding:20px;color:var(--mute)}
svg{display:block}
.who{display:flex;align-items:center;gap:12px;padding:0 12px;margin-bottom:24px;font-weight:600}
.face{flex:none;display:flex;align-items:center;justify-content:center;width:32px;height:32px;border-radius:16px;color:#fff;font-weight:600}
.looks{display:grid;grid-template-columns:repeat(auto-fill,minmax(184px,1fr));gap:12px;padding:16px 20px 20px}
.look{display:block;border-radius:10px;padding:8px;box-shadow:inset 0 0 0 1px var(--line)}
.look:hover{background:var(--raised)}
.look.on{box-shadow:inset 0 0 0 2px var(--acc)}
.look b{display:block;font-weight:600;padding:8px 4px 0}
.look span{display:block;color:var(--mute);font-size:13px;padding:0 4px 4px}
.mini{display:block;width:100%;border-radius:6px}
.text h2{margin:24px 0 8px}.text p,.text ul{max-width:680px;margin:0 0 12px;color:var(--dim)}.text ul{padding-left:20px}.text li{margin-bottom:8px}.text b{color:var(--ink);font-weight:600}
.colors{display:flex;gap:8px}.colors input{appearance:none;width:32px;height:32px;padding:0;border:0;border-radius:16px;margin:0;cursor:pointer;background:var(--c)}
.colors input:checked{box-shadow:0 0 0 2px var(--page),0 0 0 4px var(--ink)}
";

fn css() -> String { format!(":root{{{}}}{CSS}", theme::css()) }
pub fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;") }
pub fn file_name(p: &str) -> String { std::path::Path::new(p).file_name().map_or(String::new(), |n| n.to_string_lossy().into()) }
fn enc(s: &str) -> String { url::form_urlencoded::byte_serialize(s.as_bytes()).collect() }
fn seg(k: &str, now: &str, v: &[(&str, &str)]) -> String {
    let a: String = v.iter().map(|(val, name)| format!("<a class='{}' href='ruprox://do/set?k={k}&v={}'>{name}</a>", if *val == now { "on" } else { "" }, enc(val))).collect();
    format!("<div class=seg>{a}</div>")
}
fn switch(k: &str, on: bool) -> String { format!("<a class='sw {}' href='ruprox://do/set?k={k}&v={}'><i></i></a>", if on { "on" } else { "" }, !on as u8) }
fn row(name: &str, hint: &str, ctl: &str) -> String {
    format!("<div class=row><div>{name}{}</div>{ctl}</div>", if hint.is_empty() { String::new() } else { format!("<p>{hint}</p>") })
}
/// Il segno di RuProx: asta, freccia in avanti e il filo verde.
fn mark(size: u32, tile: bool) -> String {
    let (w, view, bg, ink, leg) = if tile { (size, "0 0 64 64", "<rect width=64 height=64 rx=15 fill='#141615'/>", "#f3f4f2", "#5fc79c") } else { (size * 38 / 40, "13 12 38 40", "", "currentColor", "var(--acc)") };
    format!("<svg width={w} height={size} viewBox='{view}' role=img aria-label=RuProx>{bg}<path fill='{ink}' d='M13 12h9v40h-9zM26 12h10l15 15-15 15H26l15-15z'/><path fill='{leg}' d='M31 45h10l7 7H38z'/></svg>")
}
fn face(p: &profiles::Profile) -> String { format!("<i class=face style='background:#{:06x};font-style:normal'>{}</i>", theme::face(p.color), escape(&p.name.chars().next().unwrap_or('?').to_uppercase().to_string())) }
/// Anteprima di un tema: una finestra in miniatura con i suoi colori.
fn looks(go: &str) -> String {
    let now = store::get().set.look.clone();
    let l: String = theme::LOOKS.iter().map(|l| {
        let c = if store::dark() { &l.dark } else { &l.light };
        let h = |v: u32| format!("#{v:06x}");
        format!("<a class='look {}' href='ruprox://do/set?k=look&v={}{go}'><svg class=mini viewBox='0 0 168 88'><rect width=168 height=88 fill='{}'/><path d='M8 16V9q0-4 4-4h44q4 0 4 4v7z' fill='{}'/><path d='M14 14h40v2H14z' fill='{}'/><path d='M0 16h168v16H0z' fill='{}'/><rect x=34 y=19 width=100 height=10 rx=3 fill='{}'/><path d='M0 32h168v56H0z' fill='{}'/><rect x=24 y=46 width=88 height=12 rx=3 fill='{}' stroke='{}'/><rect x=116 y=46 width=28 height=12 rx=3 fill='{}'/><path d='M24 68h56v4H24z' fill='{}'/></svg><b>{}</b><span>{}</span></a>", if l.id == now { "on" } else { "" }, l.id, h(c.strip), h(c.bar), h(c.acc), h(c.bar), h(c.field), h(c.page), h(c.card), h(c.line), h(c.acc), h(c.mute), l.name, l.hint)
    }).collect();
    format!("<div class=looks>{l}</div>")
}
fn doc(title: &str, style: &str, body: &str) -> String { format!("<!doctype html><html lang=it><meta charset=utf-8><title>{title}</title><style>{}{style}</style>{body}", css()) }
fn shell(at: &str, title: &str, body: &str) -> String {
    let nav: String = [("settings", "Impostazioni"), ("profiles", "Profili"), ("bookmarks", "Preferiti"), ("history", "Cronologia"), ("downloads", "Download"), ("extensions", "Estensioni"), ("rules", "Siti e annunci"), ("about", "Informazioni")].iter().map(|(u, n)| format!("<a class='{}' href='ruprox://{u}/'>{n}</a>", if *u == at { "on" } else { "" })).collect();
    let me = profiles::current();
    doc(title, "", &format!("<div class=shell><nav class=side><div class=who>{}{}</div>{nav}</nav><main class=body>{body}</main></div>", face(&me), escape(&me.name)))
}
/// Pagina di testo; durante la configurazione riporta al punto lasciato.
fn paper(title: &str, body: &str) -> String {
    let b = format!("<h1>{title}</h1><div class=text>{body}</div>");
    if store::get().set.setup { shell("about", title, &b) } else { doc(title, "", &format!("<main class=body style='margin:0 auto;padding-left:40px'><p style='margin-bottom:24px'><a class=btn href='ruprox://setup/?p=2'>Torna alla configurazione</a></p>{b}</main>")) }
}
/// Data e ora locali.
fn local(t: u64) -> (String, String) {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    let n = (t + 11_644_473_600) * 10_000_000;
    let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut u, mut l) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        _ = windows::Win32::System::Time::FileTimeToSystemTime(&f, &mut u);
        _ = windows::Win32::System::Time::SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
    }
    const M: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
    (format!("{} {} {}", l.wDay, M[(l.wMonth.clamp(1, 12) - 1) as usize], l.wYear), format!("{:02}:{:02}", l.wHour, l.wMinute))
}
fn host(u: &str) -> String { url::Url::parse(u).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_default() }

pub fn page(url: &str, private: bool) -> Option<String> {
    let name = url.strip_prefix("ruprox://")?.split(['#', '?', '/']).next()?;
    let q = |k: &str| url::Url::parse(url).ok().and_then(|u| u.query_pairs().find(|p| p.0 == k).map(|p| p.1.into_owned())).unwrap_or_default();
    Some(match name {
        "home" => if private { private_home() } else { home() },
        "settings" => settings(),
        "history" => history(),
        "rules" => rules(!q("errore").is_empty()),
        "extensions" => if private { shell("extensions", "Estensioni", "<h1>Estensioni</h1><p class=dim>Nelle finestre private le estensioni sono spente</p>") } else { extensions() },
        "setup" => setup(q("p").parse().unwrap_or(1)),
        "profiles" => people(&q("elimina"), &q("errore")),
        "about" => about(),
        "updates" => updates(q("attendi") == "1"),
        "terms" => paper("Condizioni d'uso", &format!("<p>Versione del {}</p>{}", terms_day(), include_str!("../assets/condizioni.html"))),
        "privacy" => paper("Informativa sulla privacy", &format!("<p>Versione del {}</p>{}", terms_day(), include_str!("../assets/privacy.html"))),
        "licenses" => paper("Licenze", &format!("<p><a class=btn href='ruprox://chromium/'>Licenze di Chromium</a></p><p>Il logo e l'interfaccia di RuProx sono di Gabriel. Queste sono le librerie Rust incluse. La libreria adblock è di Brave, con licenza MPL 2.0: il codice è nel deposito indicato accanto al nome.</p><p>I filtri di EasyList, uBlock Origin e HaGeZi e gli script raccolti da Ghostery non sono inclusi: RuProx li scarica dai loro siti e restano soggetti alle rispettive licenze.</p><pre style='white-space:pre-wrap;font:12px/18px Consolas;overflow-wrap:anywhere'>{}</pre>", escape(include_str!("../assets/licenze-rust.txt")))),
        "chromium" => std::env::current_exe().ok().and_then(|e| std::fs::read_to_string(e.with_file_name("licenze-chromium.html")).ok()).unwrap_or_else(|| error(url, "Manca il file licenze-chromium.html nella cartella di RuProx")),
        "bookmarks" => {
            let m = store::get().marks.clone();
            let l: String = m.iter().rev().map(|e| format!("<div class=item>{}<a class=t href=\"{}\">{}</a><span>{}</span><a class=x href=\"ruprox://do/unmark?u={}\">Togli</a></div>", sign(&e.url, &host(&e.url)), escape(&e.url), escape(&e.title), escape(&host(&e.url)), enc(&e.url))).collect();
            shell("bookmarks", "Preferiti", &format!("<h1>Preferiti</h1><div class=card>{}</div>", if l.is_empty() { "<div class=empty>Nessun preferito. La stella nella barra degli indirizzi aggiunge la pagina aperta</div>".into() } else { l }))
        }
        "downloads" => {
            let live = LIVE.lock().unwrap().clone();
            let d = store::get().downloads.clone();
            let mut l: String = live.iter().rev().map(|x| {
                let pc = if x.total > 0 { x.got as f64 * 100. / x.total as f64 } else { 0. };
                let size = if x.total > 0 { format!("{} di {}", mb(x.got), mb(x.total)) } else { mb(x.got) };
                format!("<div class='item run'><a class=t>{}</a><span>{size}, {}/s</span><a class=x href='ruprox://do/stop?i={}'>Annulla</a><i style='width:{pc:.1}%'></i></div>", escape(&file_name(&x.path)), mb(x.speed), x.id)
            }).collect();
            l.extend(d.iter().enumerate().rev().map(|(i, e)| {
                let (day, h) = local(e.t);
                let ctl = if std::path::Path::new(&e.title).exists() { format!("<a class=x href='ruprox://do/show?i={i}'>Mostra nella cartella</a>") } else { "<span>File spostato o eliminato</span>".into() };
                format!("<div class=item><a class=t>{}</a><span>{day}, {h}</span>{ctl}</div>", escape(&file_name(&e.title)))
            }));
            let tick = if live.is_empty() { "" } else { "<meta http-equiv=refresh content=1>" };
            shell("downloads", "Download", &format!("{tick}<div class=top><h1>Download</h1><a class=btn href='ruprox://do/clear?w=downloads'>Svuota elenco</a></div><div class=card>{}</div><p class=dim>Svuotare l'elenco non elimina i file</p>", if l.is_empty() { "<div class=empty>Nessun download</div>".into() } else { l }))
        }
        _ => return None,
    })
}

fn mb(b: i64) -> String { if b < 1_000_000 { format!("{} KB", b / 1000) } else { format!("{:.1} MB", b as f64 / 1e6).replace('.', ",") } }
fn private_home() -> String {
    doc("Finestra privata", "main{width:560px;max-width:90%;margin:18vh auto}p{margin-bottom:12px}", "<main><h1>Finestra privata</h1><p>Cronologia, cookie e dati dei siti restano in memoria e spariscono quando chiudi l'ultima finestra privata.</p><p class=dim>I file scaricati e i preferiti restano. I siti, il tuo gestore di rete e chi amministra il computer possono comunque vedere la navigazione.</p></main>")
}
/// Migliaia separate dal punto.
pub fn thousands(n: u64) -> String { let s = n.to_string(); s.as_bytes().rchunks(3).rev().map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join(".") }
/// L'icona del sito o, se non è ancora nota, la sua iniziale.
fn sign(url: &str, name: &str) -> String {
    match store::icon(url) { Some((d, pale)) => format!("<img class='fav{}' src='{d}' alt=''>", if pale { " pale" } else { "" }), None => format!("<i class=fav data-h=\"{}\">{}</i>", escape(&shield::host(url)), escape(&name.chars().next().unwrap_or(' ').to_uppercase().to_string())) }
}
const START: [(&str, &str); 4] = [("YouTube", "https://www.youtube.com/"), ("Gmail", "https://mail.google.com/"), ("Wikipedia", "https://it.wikipedia.org/"), ("Google Maps", "https://www.google.com/maps")];
/// Siti della pagina iniziale di cui manca l'icona.
pub fn no_icon() -> Vec<String> {
    let mut v: Vec<String> = {
        let g = store::get();
        if !g.set.history { return vec![] }
        let top = g.top(8);
        let start = START.iter().filter(|_| top.is_empty()).map(|s| s.1.to_string());
        top.iter().map(|t| t.1.clone()).chain(start).chain(g.marks.iter().rev().take(8).map(|m| m.url.clone())).chain(g.history.iter().rev().take(12).map(|e| e.url.clone())).collect()
    };
    let mut seen = std::collections::HashSet::new();
    v.retain(|u| seen.insert(shield::host(u)) && store::icon(u).is_none());
    v
}
/// Le due liste dell'utente: dove gli annunci passano e che cosa non passa mai.
fn rules(bad: bool) -> String {
    let (allow, ban): (Vec<String>, Vec<String>) = { let g = store::get(); (g.sites.iter().filter(|s| s.1.ads == Some(false)).map(|s| s.0.clone()).collect(), g.banned.iter().cloned().collect()) };
    let card = |title: &str, hint: &str, act: &str, l: &[String], none: &str| {
        let rows: String = l.iter().map(|d| format!("<div class=item>{}<a class=t>{}</a><a class=x href='ruprox://do/un{act}?d={}'>Togli</a></div>", sign(&format!("https://{d}/"), d), escape(d), enc(d))).collect();
        format!("<h2>{title}</h2><p class=dim style='margin-bottom:12px;max-width:640px'>{hint}</p><form action='ruprox://do/{act}' style='display:flex;gap:8px;margin:0 0 12px'><input name=d required autocomplete=off placeholder='esempio.it' aria-label='{title}' style='width:320px'><button class=btn>Aggiungi</button></form><div class=card>{}</div>", if rows.is_empty() { format!("<div class=empty>{none}</div>") } else { rows })
    };
    let err = if bad { "<p class=card style='padding:12px 20px'>Scrivi un dominio, per esempio sito.it</p>" } else { "" };
    let off = if store::get().set.ads { "" } else { "<p class=card style='padding:12px 20px'>Il blocco degli annunci è spento per tutti i siti: ora vale solo l'elenco dei bloccati</p>" };
    shell("rules", "Siti e annunci", &format!("<h1>Siti e annunci</h1>{err}{off}{}{}",
        card("Consentiti", "Su questi siti e sui loro sottodomini RuProx lascia passare annunci e tracciatori", "allow", &allow, "Nessun sito. Puoi aggiungerli anche dallo scudo"),
        card("Bloccati", "Ciò che arriva da questi domini è fermato su ogni altro sito, anche se consentito. Se apri tu uno di questi siti, si vede normalmente", "ban", &ban, "Nessun dominio")))
}
fn extensions() -> String {
    let l: String = ext::known().iter().map(|e| {
        let pic = e.icon.as_ref().filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).and_then(|p| std::fs::read(p).ok()).map_or_else(|| format!("<i class=fav>{}</i>", escape(&e.name.chars().next().unwrap_or(' ').to_uppercase().to_string())), |b| { use base64::Engine as _; format!("<img class=fav alt='' src='data:image/png;base64,{}'>", base64::engine::general_purpose::STANDARD.encode(b)) });
        format!("<div class=item>{pic}<a class=t>{}</a>{}</div>", escape(&e.name), if e.options.is_empty() { String::new() } else { format!("<a class=x href='ruprox://do/options?id={}'>Opzioni</a>", enc(&e.id)) })
    }).collect();
    shell("extensions", "Estensioni", &format!("<div class=top><h1>Estensioni</h1><a class=btn href='ruprox://do/manage'>Spegni o rimuovi</a><a class='btn main' href='ruprox://do/store'>Chrome Web Store</a></div><div class=card>{}</div><p class=dim style='max-width:640px'>Le usi dal pulsante accanto allo scudo. Un'estensione può leggere e cambiare le pagine che apri: installa solo quelle di cui ti fidi. Nelle finestre private sono spente. Alcune, come quelle che gestiscono le schede, possono funzionare solo in parte.</p>", if l.is_empty() { "<div class=empty>Nessuna estensione accesa</div>".into() } else { l }))
}
fn home() -> String {
    let (engine, top, marks, last, total) = { let g = store::get(); (g.set.engine.clone(), g.top(8), g.marks.clone(), g.history.iter().rev().take(40).cloned().collect::<Vec<_>>(), g.blocked + shield::fresh()) };
    let (search, me) = (store::search_url(), profiles::current());
    let tile = |n: &str, u: &str| format!("<a class=tile href=\"{}\">{}<span>{}</span></a>", escape(u), sign(u, n), escape(n));
    let grid = |t: &str, l: String| format!("<section><h2>{t}</h2><div class=grid>{l}</div></section>");
    let mut left = String::new();
    if !marks.is_empty() { left += &grid("Preferiti", marks.iter().rev().take(8).map(|e| tile(&e.title, &e.url)).collect()) }
    left += &if top.is_empty() { grid("Per iniziare", START.iter().map(|e| tile(e.0, e.1)).collect()) } else { grid("Più visitati", top.iter().map(|e| tile(&e.0, &e.1)).collect()) };
    let mut seen = std::collections::HashSet::new();
    let recent: String = last.iter().filter(|e| seen.insert(if e.title.is_empty() { e.url.clone() } else { format!("{} {}", host(&e.url), e.title) })).take(6).map(|e| format!("<a href=\"{}\">{}<div><span>{}</span><em>{}</em></div></a>", escape(&e.url), sign(&e.url, &host(&e.url)), escape(if e.title.is_empty() { &e.url } else { &e.title }), escape(&host(&e.url)))).collect();
    let right = format!("<aside>{}<div class=card id=stop><strong>{}</strong><p>annunci e tracciatori fermati in questo profilo</p><a href='ruprox://settings/#protezione'>Protezione</a></div></aside>", if recent.is_empty() { String::new() } else { format!("<h2>Riprendi da qui</h2><div class='card last'>{recent}</div>") }, thousands(total));
    doc("Nuova scheda", "
body{overflow-x:hidden}
.head{position:relative}.art{position:absolute;right:16px;bottom:40px;color:var(--raised);z-index:-1}
main{max-width:1120px;margin:0 auto;padding:12vh 48px 32px;box-sizing:border-box;min-height:100vh;display:flex;flex-direction:column}
header{display:flex;align-items:center;gap:16px;margin-bottom:24px}
header b{font-size:28px;line-height:36px;font-weight:600;letter-spacing:-.3px}
form{display:flex;gap:8px;max-width:720px;margin-bottom:56px}
form input{flex:1;min-width:0;height:52px;font-size:16px;padding:12px 20px;border-radius:12px}
form .btn{height:52px;padding:0 28px;border-radius:12px;font-weight:600}
.cols{display:grid;grid-template-columns:minmax(0,1fr) 320px;gap:48px;flex:1;align-items:start}
section{margin-bottom:32px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:12px;margin-top:12px}
.tile{display:flex;align-items:center;gap:12px;padding:12px;border-radius:12px;background:var(--card);border:1px solid var(--line);min-width:0}
.tile:hover,.last a:hover{background:var(--raised)}
.tile span{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
aside .card{overflow:hidden;margin:12px 0 24px}
.last a{display:flex;align-items:center;gap:12px;padding:8px 16px;border-top:1px solid var(--line)}.last a:first-child{border-top:0}.last div{min-width:0}
.last span,.last em{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.last em{font-style:normal;font-size:13px;color:var(--mute)}
#stop{padding:16px}#stop strong{display:block;font-size:32px;line-height:40px;font-weight:600;font-variant-numeric:tabular-nums}#stop p{color:var(--dim);margin-bottom:12px}#stop a{color:var(--acc)}
footer{color:var(--mute);font-size:13px;padding-top:24px}footer a{color:var(--dim)}
@media(max-width:900px){.cols{grid-template-columns:1fr;gap:0}main{padding:8vh 24px 24px}.art{display:none}}
", &format!("<main><div class=head><div class=art>{}</div><header>{}<b>RuProx</b></header><form action='{}'><input name=q autocomplete=off placeholder='Cerca con {}'><button class='btn main'>Cerca</button></form></div><div class=cols><div>{left}</div>{right}</div><footer>Profilo {} · Realizzato da Gabriel, <a href='https://gabrielstudio.dev/'>gabrielstudio.dev</a></footer></main>", mark(224, false), mark(32, false), search.split('?').next().unwrap(), escape(&engine), escape(&me.name)))
}
fn colors(now: usize) -> String { (0..theme::FACES.len()).map(|i| format!("<input type=radio name=c value={i} style='--c:#{:06x}' aria-label='Colore {}' {}>", theme::face(i), i + 1, if i == now % theme::FACES.len() { "checked" } else { "" })).collect() }
fn terms_day() -> String { let mut p = profiles::TERMS.split('-'); let (y, m, d) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap()); format!("{}/{m}/{y}", d) }
/// Configurazione del primo avvio, uguale per ogni profilo nuovo.
fn setup(p: usize) -> String {
    let ok = profiles::terms_ok();
    // Senza condizioni accettate non si va oltre.
    let p = if p > 2 && !ok { 2 } else { p.clamp(1, 6) };
    let (s, me) = (store::get().set.clone(), profiles::current());
    let next = |n: usize, t: &str| format!("<div class=go><a class='btn main' href='ruprox://setup/?p={n}'>{t}</a>{}</div>", if p > 1 { format!("<a class=btn href='ruprox://setup/?p={}'>Indietro</a>", p - 1) } else { String::new() });
    let engines: Vec<(&str, &str)> = store::ENGINES.iter().map(|e| (e.0, e.0)).collect();
    let body = match p {
        1 => format!("<h1>Un browser tuo,<br>dalla cornice al motore</h1><p class=lead>RuProx è scritto in Rust e mostra le pagine con Chromium. Ferma annunci e tracciatori e tiene separati i tuoi account.</p><p class=lead>In pochi passaggi scegli profilo, aspetto e protezione. Potrai cambiare tutto dalle impostazioni.</p>{}<p class=by>Realizzato da Gabriel, gabrielstudio.dev</p>", next(2, "Inizia")),
        2 => format!("<h1>Condizioni e privacy</h1><p class=lead>I punti essenziali. I testi completi valgono più del riassunto.</p><div class=card>{}{}{}{}</div>{}",
            row("I dati restano qui", "Cronologia, preferiti e accessi sono salvati su questo computer. L'autore non riceve nulla", ""),
            row("Collegamenti esterni", "Oltre ai siti che apri, RuProx contatta Google per i componenti di Chromium ed EasyList, uBlock Origin e GitHub per i filtri e gli aggiornamenti", ""),
            row("Nessuna garanzia", "Il programma è gratuito e fornito così com'è, nei limiti consentiti dalla legge", ""),
            row("Testi completi", "", "<a class=btn href='ruprox://terms/'>Condizioni d'uso</a><a class=btn href='ruprox://privacy/'>Privacy</a><a class=btn href='ruprox://licenses/'>Licenze</a>"),
            if ok { format!("<p class=dim>Hai già accettato questa versione.</p>{}", next(3, "Continua")) } else { "<form action='ruprox://do/accept'><input type=hidden name=go value='setup/?p=3'><label class=yes><input type=checkbox required><span>Ho letto e accetto le condizioni d'uso, e ho preso visione dell'informativa sulla privacy</span></label><div class=go><button class='btn main'>Accetta e continua</button><a class=btn href='ruprox://setup/?p=1'>Indietro</a></div></form>".into() }),
        3 => format!("<h1>Il tuo profilo</h1><p class=lead>Ogni profilo ha account, cookie, cronologia e preferiti separati. Puoi usarne uno per il lavoro e uno per te, ciascuno con il suo account Google.</p><form action='ruprox://do/profile'><input type=hidden name=id value='{}'><input type=hidden name=go value='setup/?p=4'><div class=card><div class=row><div>Nome</div><input name=n maxlength=24 required value=\"{}\" style='width:260px'></div><div class=row><div>Colore</div><div class=colors>{}</div></div></div><p class=dim>Per collegare un account Google accedi da YouTube o Gmail quando la configurazione è finita: resterà solo in questo profilo.</p><div class=go><button class='btn main'>Continua</button><a class=btn href='ruprox://setup/?p=2'>Indietro</a></div></form>", me.id, escape(&me.name), colors(me.color)),
        4 => format!("<h1>Aspetto</h1><p class=lead>Il tema colora la finestra, i menu e le pagine di RuProx. Provane quanti vuoi: cambia subito.</p><div class=card>{}{}</div>{}", row("Luminosità", "Vale anche per i siti che ne hanno una scura", &seg("theme", &s.theme, &[("system", "Come Windows"), ("light", "Chiaro"), ("dark", "Scuro")])), looks(""), next(5, "Continua")),
        5 => format!("<h1>Protezione e ricerca</h1><p class=lead>Lo scudo accanto alla barra degli indirizzi mostra cosa è stato fermato e permette eccezioni per ogni sito.</p><div class=card>{}{}{}{}</div>{}",
            row("Blocca annunci e tracciatori", "Con i filtri di EasyList, uBlock Origin e HaGeZi", &switch("ads", s.ads)),
            row("Blocca i cookie di altri siti", "Limita chi ti segue da un sito all'altro", &switch("cookies", s.cookies)),
            row("JavaScript", "Senza, molti siti non funzionano. Si può spegnere anche su un solo sito", &switch("js", s.js)),
            row("Motore di ricerca", "", &seg("engine", &s.engine, &engines)), next(6, "Continua")),
        _ => "<h1>Tutto pronto</h1><p class=lead>Il giro guidato mostra in meno di un minuto dove trovare schede, scudo, profili e temi. Lo ritrovi quando vuoi nel menu.</p><div class=go><a class='btn main' href='ruprox://do/finish?tour=1'>Fai il giro guidato</a><a class=btn href='ruprox://do/finish'>Vai al browser</a></div>".into(),
    };
    let steps: String = ["Benvenuto", "Condizioni", "Profilo", "Aspetto", "Protezione", "Pronto"].iter().enumerate().map(|(i, n)| format!("<li class='{}'>{n}</li>", if i + 1 == p { "on" } else if i + 1 < p { "ok" } else { "" })).collect();
    doc("Configurazione", "
.set{display:grid;grid-template-columns:304px minmax(0,1fr);min-height:100vh}
nav{position:relative;overflow:hidden;background:var(--card);border-right:1px solid var(--line);padding:40px 32px}
nav header{display:flex;align-items:center;gap:12px;font-size:20px;line-height:28px;font-weight:600;margin-bottom:40px}
nav ol{list-style:none;margin:0;padding:0;position:relative}
nav li{padding:8px 0 8px 20px;color:var(--mute);border-left:2px solid var(--line)}
nav li.ok{color:var(--dim);border-color:var(--acc)}nav li.on{color:var(--ink);font-weight:600;border-color:var(--acc)}
nav .art{position:absolute;left:32px;bottom:40px;color:var(--raised)}@media(max-height:620px){nav .art{display:none}}
main{padding:88px 64px 48px;max-width:760px;box-sizing:content-box}
h1{font-size:36px;line-height:44px;letter-spacing:-.4px;margin-bottom:16px}
.lead{font-size:16px;line-height:24px;color:var(--dim);max-width:600px;margin-bottom:16px}
main .card{margin:24px 0}
.go{display:flex;gap:8px;margin-top:32px}.go .btn{padding:12px 24px;border-radius:10px}.go .main{font-weight:600}
.by{color:var(--mute);margin-top:64px}
.yes{display:flex;gap:12px;align-items:flex-start;cursor:pointer}.yes input{flex:none;width:20px;height:20px;margin:0;padding:0;accent-color:var(--acc)}
@media(max-width:860px){.set{grid-template-columns:1fr}nav{display:none}main{padding:40px 24px}}
", &format!("<div class=set><nav><div class=art>{}</div><header>{}RuProx</header><ol>{steps}</ol></nav><main>{body}</main></div>", mark(232, false), mark(28, false)))
}
fn people(del: &str, err: &str) -> String {
    let all = profiles::list();
    if let Some(p) = all.iter().find(|p| !del.is_empty() && p.id == del) {
        return shell("profiles", "Elimina profilo", &format!("<h1>Eliminare il profilo {}?</h1><p class=dim style='max-width:560px'>Cronologia, preferiti, cookie e accessi di questo profilo verranno cancellati da questo computer e non si potranno recuperare. Gli account online e i file scaricati restano.</p><p style='margin-top:24px;display:flex;gap:8px'><a class=btn style='background:#b3261e;color:#fff' href='ruprox://do/drop?id={}'>Elimina il profilo</a><a class=btn href='ruprox://profiles/'>Annulla</a></p>", escape(&p.name), p.id));
    }
    let l: String = all.iter().map(|p| {
        let mine = p.id == profiles::me();
        let ctl = if mine { "<span class=dim>In uso</span>".into() } else { format!("<a class=btn href='ruprox://do/open?id={}'>Apri</a>{}", p.id, if p.id.is_empty() { String::new() } else { format!("<a class=btn href='ruprox://profiles/?elimina={}'>Elimina</a>", p.id) }) };
        format!("<div class=card><div class=row>{}<div style='flex:1'>{}</div>{ctl}</div><form class=row action='ruprox://do/profile'><input type=hidden name=id value='{}'><input type=hidden name=go value='profiles/'><div style='flex:1' class=colors>{}</div><input name=n maxlength=24 required value=\"{1}\" aria-label=Nome style='width:200px'><button class=btn>Salva</button></form></div>", face(p), escape(&p.name), p.id, colors(p.color))
    }).collect();
    let err = if err.is_empty() { String::new() } else { format!("<p class=card style='padding:12px 20px'>{}</p>", escape(err)) };
    shell("profiles", "Profili", &format!("<div class=top><h1>Profili</h1><a class='btn main' href='ruprox://do/new'>Aggiungi profilo</a></div><p class=dim style='margin-bottom:24px;max-width:640px'>Ogni profilo si apre in una finestra sua, con account, cookie, cronologia, preferiti e temi separati. Accedi a Google con un account diverso in ciascuno.</p>{err}{l}"))
}
fn about() -> String {
    shell("about", "Informazioni", &format!("<div style='display:flex;align-items:center;gap:20px;margin-bottom:32px'>{}<div><h1 style='margin:0'>RuProx</h1><p class=dim>Versione {}, con Chromium {}</p></div></div><div class=card>{}{}{}{}{}{}</div>", mark(72, true), env!("CARGO_PKG_VERSION"), cef::sys::CHROME_VERSION_MAJOR,
        row("Realizzato da Gabriel", "gabrielstudio.dev", "<a class=btn href='https://gabrielstudio.dev/'>Apri il sito</a>"),
        row("Aggiornamenti", &told(&update::state()), "<a class=btn href='ruprox://updates/'>Apri</a>"),
        row("Giro guidato", "Schede, scudo, profili e temi", "<a class=btn href='ruprox://do/tour'>Ricomincia</a>"),
        row("Condizioni d'uso", "", "<a class=btn href='ruprox://terms/'>Leggi</a>"),
        row("Privacy", "", "<a class=btn href='ruprox://privacy/'>Leggi</a>"),
        row("Licenze", "Chromium, librerie Rust e filtri", "<a class=btn href='ruprox://licenses/'>Leggi</a>")))
}
/// Stato degli aggiornamenti in parole.
fn told(s: &update::State) -> String {
    use update::State::*;
    if !update::installed() { return "Questa è una copia portatile: non si aggiorna da sola".into() }
    match s {
        Never => "Non ho ancora controllato".into(),
        Checking => "Sto controllando".into(),
        Loading(p) => format!("Scarico la nuova versione: {p}%"),
        Ready(v) => format!("La versione {} è pronta: si installa quando chiudi RuProx", escape(v)),
        Fresh(t) => { let (d, h) = local(*t); format!("RuProx è aggiornato. Ultimo controllo il {d}, {h}") }
        Failed(e) => format!("Il controllo non è riuscito. {}", escape(e)),
    }
}
/// `wait`: il controllo è appena stato chiesto e potrebbe non aver ancora scritto nulla.
fn updates(wait: bool) -> String {
    use update::State::*;
    let s = update::state();
    let busy = matches!(s, Checking | Loading(_));
    // Senza script la pagina segue il lavoro ricaricandosi.
    let turn = if busy || wait { "<meta http-equiv=refresh content='1;url=ruprox://updates/'>" } else { "" };
    let ctl = if !update::installed() { "" } else if matches!(s, Ready(_)) { "<a class='btn main' href='ruprox://do/restart'>Riavvia e aggiorna</a>" } else if busy || wait { "" } else { "<a class=btn href='ruprox://do/check'>Controlla ora</a>" };
    let auto = if update::installed() { row("Aggiornamenti automatici", "Cerca una versione nuova all'avvio e ogni sei ore", &switch("updates", store::get().set.updates)) } else { String::new() };
    shell("about", "Aggiornamenti", &format!("{turn}<h1>Aggiornamenti</h1><div class=card>{}{auto}</div><p class=dim style='max-width:640px'>Le versioni nuove correggono anche i problemi di sicurezza di Chromium. Arrivano da GitHub e si installano solo se la firma è quella dell'autore. Se usi più profili, chiudili tutti.</p>", row(&format!("RuProx {}", env!("CARGO_PKG_VERSION")), &if wait && !busy { "Sto controllando".into() } else { told(&s) }, ctl)))
}
fn settings() -> String {
    let s = store::get().set.clone();
    let engines: Vec<(&str, &str)> = store::ENGINES.iter().map(|e| (e.0, e.0)).collect();
    let z = s.zoom.to_string();
    let card = |t: &str, r: &[String]| format!("<h2 id={}>{t}</h2><div class=card>{}</div>", t.split(' ').next().unwrap().to_lowercase(), r.concat());
    let rules: Vec<_> = store::get().sites.iter().map(|(h, s)| (h.clone(), *s)).collect();
    let filters = match (s.ads, shield::ready(), shield::updated()) { (false, ..) => "Spento".into(), (_, true, Some(t)) => { let (d, h) = local(t); format!("Filtri aggiornati il {d}, {h}") } _ => "Sto preparando i filtri".into() };
    let body = [
        "<h1>Impostazioni</h1>".to_string(),
        card("Aspetto", &[
            row("Luminosità", "Vale anche per i siti che ne hanno una scura", &seg("theme", &s.theme, &[("system", "Come Windows"), ("light", "Chiaro"), ("dark", "Scuro")])),
            looks(""),
            row("Barra dei preferiti", "Ctrl+Maiusc+B", &switch("bar", s.bar)),
            row("Zoom iniziale", "", &seg("zoom", &z, &[("80", "80%"), ("90", "90%"), ("100", "100%"), ("110", "110%"), ("125", "125%"), ("150", "150%")])),
        ]),
        card("Ricerca e avvio", &[
            row("Motore di ricerca", "", &seg("engine", &s.engine, &engines)),
            if update::installed() { row("Browser predefinito", "Apri con RuProx i collegamenti degli altri programmi", "<a class=btn href='ruprox://do/default'>Scegli in Windows</a>") } else { String::new() },
            row("All'avvio apri", "", &seg("startup", &s.startup, &[("new", "Nuova scheda"), ("home", "Pagina iniziale"), ("session", "Ultima sessione")])),
            row("Pagina iniziale", "Vuota: la nuova scheda di RuProx", &format!("<form action='ruprox://do/set' style='display:flex;gap:8px;margin:0'><input type=hidden name=k value=home><input name=v value=\"{}\" placeholder='esempio.it' style='width:240px'><button class=btn>Salva</button></form>", escape(&s.home))),
        ]),
        card("Protezione", &[
            row("Blocca annunci e tracciatori", &filters, &switch("ads", s.ads)),
            row("Blocca i cookie di altri siti", "Se un accesso con un altro account non riesce, prova a spegnerlo", &switch("cookies", s.cookies)),
            row("JavaScript", "Senza, molti siti non funzionano. Vale dalla prossima pagina", &switch("js", s.js)),
            row("Siti consentiti e bloccati", "I tuoi elenchi", "<a class=btn href='ruprox://rules/'>Apri</a>"),
            rules.iter().map(|(h, s)| { let mut v = vec![]; if s.ads == Some(false) { v.push("annunci consentiti") } match s.js { Some(true) => v.push("JavaScript acceso"), Some(false) => v.push("JavaScript spento"), _ => {} } row(&escape(h), &v.join(", "), &format!("<a class=btn href='ruprox://do/unrule?h={}'>Togli</a>", enc(h))) }).collect(),
        ]),
        card("Privacy", &[
            row("Conserva la cronologia", "", &switch("history", s.history)),
            row("Resta connesso ai siti", "Spento, cookie e dati dei siti si cancellano a ogni avvio", &switch("keep", s.keep)),
            row("Cronologia", "", "<a class=btn href='ruprox://do/clear?w=history'>Cancella</a>"),
            row("Cookie e dati dei siti", "Esce da tutti gli account", "<a class=btn href='ruprox://do/clear?w=sites'>Cancella</a>"),
        ]),
    ].concat();
    shell("settings", "Impostazioni", &body)
}
fn history() -> String {
    let h: Vec<Entry> = store::get().history.iter().rev().take(500).cloned().collect();
    let (mut out, mut last) = (String::new(), String::new());
    let mut icons = std::collections::HashMap::new();
    for e in &h {
        let (day, t) = local(e.t);
        if day != last { if !last.is_empty() { out += "</div>" } out += &format!("<h2>{day}</h2><div class=card>"); last = day }
        out += &format!("<div class=item><span>{t}</span>{}<a class=t href=\"{}\">{}</a><span>{}</span><a class=x href=\"ruprox://do/forget?t={}&u={}\">Rimuovi</a></div>", icons.entry(host(&e.url)).or_insert_with(|| sign(&e.url, &host(&e.url))), escape(&e.url), escape(&e.title), escape(&host(&e.url)), e.t, enc(&e.url));
    }
    out += if h.is_empty() { "<div class=card><div class=empty>Nessuna pagina visitata</div></div>" } else { "</div>" };
    shell("history", "Cronologia", &format!("<div class=top><h1>Cronologia</h1><a class=btn href='ruprox://do/clear?w=history'>Cancella tutto</a></div>{out}"))
}
pub fn error(url: &str, why: &str) -> String {
    doc("Pagina non raggiungibile", "", &error_body(url, why))
}
pub fn error_body(url: &str, why: &str) -> String {
    format!("<main style='width:640px;max-width:90%;margin:18vh auto'><h1>Pagina non raggiungibile</h1><p style='overflow-wrap:anywhere'>{}</p><p class=dim style='margin-top:8px'>{}</p><p style='margin-top:24px'><a class='btn main' href=\"{0}\">Riprova</a></p></main>", escape(url), escape(why))
}
pub fn error_css() -> String { css() }
/// Testo della barra indirizzi: indirizzo oppure ricerca.
pub fn to_url(s: &str) -> String {
    let s = s.trim();
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("view-source:") || s.starts_with("chrome://") || s.starts_with("chrome-extension://") || s.starts_with("file:///") || s.starts_with("about:") || s.starts_with("data:") { return s.into() }
    if let Some(p) = s.strip_prefix("ruprox:") { let p = p.trim_matches('/'); return if p.starts_with("do") { HOME.into() } else { format!("ruprox://{p}/") } }
    let host = s.split(['/', '?', '#']).next().unwrap_or("");
    let name = host.split(':').next().unwrap_or("");
    let ip = name.parse::<std::net::Ipv4Addr>().is_ok();
    let tld = name.rsplit_once('.').is_some_and(|(a, t)| !a.is_empty() && t.len() >= 2 && t.chars().all(char::is_alphabetic));
    if !s.contains(' ') && (name == "localhost" || ip) { return format!("http://{s}") }
    if !s.contains(' ') && tld { return format!("https://{s}") }
    store::search_url() + &enc(s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indirizzo_o_ricerca() {
        let search = store::ENGINES[0].1;
        assert_eq!(to_url("example.com/a"), "https://example.com/a");
        assert_eq!(to_url("localhost:80"), "http://localhost:80");
        assert_eq!(to_url("cos'è rust"), format!("{search}cos%27%C3%A8+rust"));
        assert_eq!(to_url("3.14"), format!("{search}3.14"));
        assert_eq!((thousands(7), thousands(1284), thousands(1000000)), ("7".into(), "1.284".into(), "1.000.000".into()));
    }
}
