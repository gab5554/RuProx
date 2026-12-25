# RuProx

Browser per Windows scritto in Rust. Le pagine le disegna Chromium, incluso nell'app tramite
[CEF](https://github.com/chromiumembedded/cef) e la libreria [`cef`](https://github.com/tauri-apps/cef-rs);
finestra, schede, barra degli indirizzi, menu, impostazioni e dati sono codice di questo progetto.
Non usa WebView2, Edge o Chrome installati.

Realizzato da Gabriel, [gabrielstudio.dev](https://gabrielstudio.dev/).

- **Profili**: ognuno ha una propria cartella e un proprio processo, quindi account Google, cookie, cronologia e preferiti separati.
- **Protezione**: annunci e tracciatori fermati con la libreria [`adblock`](https://github.com/brave/adblock-rust) di Brave e i filtri di EasyList, uBlock Origin, HaGeZi e Peter Lowe; cookie di altri siti bloccati; elenchi dei siti consentiti e dei domini sempre bloccati.
- **Estensioni**: dal Chrome Web Store, che si apre in una finestra a parte. Quelle che gestiscono le schede funzionano solo in parte; nelle finestre private sono spente.
- **JavaScript** acceso o spento, ovunque o su un solo sito.
- **Sei temi**, chiari e scuri, configurazione al primo avvio e giro guidato.

    compila            compila e crea RuProx\ruprox.exe
    compila test       prove automatiche

Servono Rust e i Build Tools di Visual Studio (C++ e CMake). La prima volta scarica Chromium.
I file di compilazione stanno in `D:\RuProx-build`: il percorso si cambia in `.cargo/config.toml`.

La cartella `RuProx` si può spostare o copiare su un altro PC, purché intera.

## Motore con H.264 e AAC

Le build ufficiali di CEF non li includono. Si usa la stessa versione compilata da [Devolutions](https://github.com/Devolutions/cef-distro)
(`v158.0.7-6`, `cef-158.0.7-windows-x64.tar.xz`, SHA-256 `ca84419feecfe77e0b42c46ff8a92dd6b0ae836c4e956b95c54b41849ffa4e8c`),
verificata con `gh attestation verify`. Sta in `D:\RuProx-build\cef-codec`, con `Release` e `Resources` riuniti in `158.0.7\cef_windows_x86_64`.
Contiene anche patch per il controllo remoto, attive solo con opzioni che RuProx non usa.

## Pubblicare una versione

1. Alza `version` in `Cargo.toml` e in `installa/Cargo.toml`, scrivi le novità in `NOVITA.txt`.
2. `compila`, poi `compila pubblica`.
3. `compila carica` manda gli aggiornamenti su GitHub, nel ramo `aggiornamenti`: RuProx li legge da lì.
4. Crea la release su GitHub e allega `RuProx-Installa.exe`. Chi clona il codice può evitare quel ramo con `git clone --single-branch`.

Chi ha già RuProx scarica solo i file cambiati. `RuProx-Installa.exe` è il programma da far scaricare; `RuProx-<versione>-completo.exe` contiene tutto e funziona senza rete.

**La chiave segreta** sta in `%USERPROFILE%\.ruprox\chiave-aggiornamenti.txt`. Fanne una copia sicura e non pubblicarla: chi la possiede può far installare qualsiasi cosa a chi usa RuProx, e senza di lei non puoi più mandare aggiornamenti.

## Struttura

| File | Compito |
|---|---|
| `lib.rs` | avvio: processi isolati di Chromium, poi il browser |
| `engine.rs` | ponte con Chromium: gli eventi del motore diventano una coda per l'interfaccia |
| `ui.rs` | finestre, schede, fuoco, tastiera |
| `chrome.rs` | cornice: disegno, menu, ricerca nella pagina, permessi |
| `layer.rs` | finestrella trasparente per ciò che sta sopra la pagina |
| `internal.rs` | configurazione, nuova scheda, impostazioni, profili, cronologia, preferiti, download, testi legali, errori |
| `profiles.rs` | profili: elenco, creazione, eliminazione, accettazione delle condizioni |
| `shield.rs` | blocco degli annunci: filtri, richieste di rete, script e riquadri |
| `theme.rs` | i colori dei temi, unica fonte per finestra e pagine |
| `store.rs` | impostazioni, cronologia, preferiti, sessione |
| `gfx.rs`, `edit.rs` | Direct2D e campi di testo |
| `update.rs` | quando cercare e applicare gli aggiornamenti |
| `installa/` | programma di installazione, aggiornamenti e `pubblica` |
| `bin/pacchetto.rs` | compone la cartella dell'app |

I dati stanno in `%LOCALAPPDATA%\RuProx`; cookie e dati dei siti nella sottocartella `motore`, gli altri profili in `profili\<id>`, i filtri in `filtri`.
`ruprox.exe --profilo=<id>` apre un profilo preciso (`principale` per il primo).

In `assets`: `logo.py` rigenera le icone, `licenze.py` l'elenco delle licenze Rust (da rifare quando cambiano le dipendenze), `condizioni.html` e `privacy.html` i testi legali. Se cambi i testi aggiorna `TERMS` in `profiles.rs`: verranno richiesti di nuovo.

## Scorciatoie

`Ctrl+T/W/Tab/1-9` schede · `Ctrl+Maiusc+T` riapri · `Ctrl+N`, `Ctrl+Maiusc+N` finestra, privata · `Ctrl+L` indirizzo ·
`Alt+←/→` indietro, avanti · `F5` ricarica · `Ctrl+F` trova · `Ctrl +/-/0` zoom · `Ctrl+D` preferito · `Ctrl+H/J` cronologia, download ·
`Ctrl+P` stampa · `F11` schermo intero · `F12` strumenti per sviluppatori

## Limiti

- H.264, AAC e HEVC sono coperti da brevetti: chi distribuisce il programma risponde delle licenze.
- Widevine arriva da solo nei primi minuti del primo avvio. I servizi che pretendono un browser certificato possono rifiutarlo.
- Google può bloccare l'accesso dai browser basati su CEF.
- Il blocco degli annunci non arriva con gli script dentro i riquadri di altri siti, e dipende dagli elenchi: YouTube cambia spesso e può tornare a mostrarne.
- Spegnere JavaScript su un solo sito vale per le porte normali (80 e 443).
- Nessun gestore di password, nessuna finestra per l'autenticazione HTTP.

## Diagnostica

`RUPROX_DATA` sposta i dati in un'altra cartella; `RUPROX_PORTA` apre la porta di debug di Chromium. Le opzioni di Chromium si passano a `ruprox.exe`, per esempio `--mute-audio`.
