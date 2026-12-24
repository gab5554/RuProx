//! Scaricamento con WinHTTP: certificati e proxy sono quelli di Windows.
use crate::{Res, STOP};
use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

struct H(*mut c_void);
impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { _ = WinHttpCloseHandle(self.0) } } } }
fn ok(p: *mut c_void) -> Res<H> { if p.is_null() { Err("Non riesco a collegarmi al sito degli aggiornamenti".into()) } else { Ok(H(p)) } }

/// Scarica al massimo `max` byte. `tick` riceve i byte arrivati; se restituisce falso si interrompe.
pub fn get(url: &str, max: usize, tick: &mut dyn FnMut(u64) -> bool) -> Res<Vec<u8>> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") { (true, r) } else if let Some(r) = url.strip_prefix("http://127.0.0.1") { (false, &url[url.len() - r.len() - 9..]) } else { return Err("Indirizzo non ammesso".into()) };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (name, port) = host.split_once(':').map_or((host, if tls { 443 } else { 80 }), |(n, p)| (n, p.parse().unwrap_or(443)));
    let net = |_| "Il collegamento con il sito degli aggiornamenti non riesce. Controlla la rete e riprova".to_string();
    unsafe {
        let s = ok(WinHttpOpen(w!("RuProx"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        _ = WinHttpSetTimeouts(s.0, 15000, 15000, 30000, 30000);
        let c = ok(WinHttpConnect(s.0, &HSTRING::from(name), port, 0))?;
        let r = ok(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if tls { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(net)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(net)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(net)?;
        if code != 200 { return Err(format!("Il sito degli aggiornamenti risponde con l'errore {code}")) }
        let (mut out, mut b) = (vec![], vec![0u8; 1 << 16]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(net)?;
            if n == 0 { return Ok(out) }
            out.extend_from_slice(&b[..n as usize]);
            if out.len() > max { return Err("Il file ricevuto è troppo grande".into()) }
            if !tick(n as u64) { return Err(STOP.into()) }
        }
    }
}
