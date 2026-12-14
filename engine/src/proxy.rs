//! Cross-platform proxy discovery: WinHTTP PAC/auto-detect on Windows, environment variables on Unix.

#[cfg(windows)]
mod imp {
    use windows_sys::{
        core::PWSTR,
        Win32::{
            Foundation::{GetLastError, GlobalFree},
            Networking::WinHttp::{
                WinHttpCloseHandle, WinHttpGetIEProxyConfigForCurrentUser, WinHttpGetProxyForUrl,
                WinHttpOpen, WinHttpSetTimeouts, ERROR_WINHTTP_LOGIN_FAILURE,
                WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_AUTOPROXY_AUTO_DETECT,
                WINHTTP_AUTOPROXY_CONFIG_URL, WINHTTP_AUTOPROXY_OPTIONS,
                WINHTTP_AUTO_DETECT_TYPE_DHCP, WINHTTP_AUTO_DETECT_TYPE_DNS_A,
                WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO,
            },
        },
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    unsafe fn take(p: PWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
        let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) });
        unsafe { GlobalFree(p as _) };
        Some(text)
    }

    enum Automatic {
        Answer(Option<String>),
        Failed,
    }

    pub fn for_url(url: &str) -> Option<String> {
        let mut config: WINHTTP_CURRENT_USER_IE_PROXY_CONFIG = unsafe { std::mem::zeroed() };
        if unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) } == 0 {
            return None;
        }
        let script = unsafe { take(config.lpszAutoConfigUrl) };
        let fixed = unsafe { take(config.lpszProxy) };
        let _ = unsafe { take(config.lpszProxyBypass) };
        if config.fAutoDetect != 0 || script.is_some() {
            if let Automatic::Answer(proxy) = automatic(url, script.as_deref()) {
                return proxy;
            }
        }
        fixed.as_deref().and_then(super::pick)
    }

    fn automatic(url: &str, script: Option<&str>) -> Automatic {
        let agent = wide("Syll");
        let session = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        if session.is_null() {
            return Automatic::Failed;
        }
        unsafe { WinHttpSetTimeouts(session, 5000, 5000, 5000, 5000) };
        let script = script.map(wide);
        let mut options: WINHTTP_AUTOPROXY_OPTIONS = unsafe { std::mem::zeroed() };
        match &script {
            Some(script) => {
                options.dwFlags = WINHTTP_AUTOPROXY_CONFIG_URL;
                options.lpszAutoConfigUrl = script.as_ptr();
            }
            None => {
                options.dwFlags = WINHTTP_AUTOPROXY_AUTO_DETECT;
                options.dwAutoDetectFlags =
                    WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
            }
        }
        let url = wide(url);
        let mut info: WINHTTP_PROXY_INFO = unsafe { std::mem::zeroed() };
        let mut found =
            unsafe { WinHttpGetProxyForUrl(session, url.as_ptr(), &mut options, &mut info) } != 0;
        if !found && unsafe { GetLastError() } == ERROR_WINHTTP_LOGIN_FAILURE {
            options.fAutoLogonIfChallenged = 1;
            found =
                unsafe { WinHttpGetProxyForUrl(session, url.as_ptr(), &mut options, &mut info) }
                    != 0;
        }
        let proxy = unsafe { take(info.lpszProxy) };
        let _ = unsafe { take(info.lpszProxyBypass) };
        unsafe { WinHttpCloseHandle(session) };
        if found {
            Automatic::Answer(proxy.as_deref().and_then(super::pick))
        } else {
            Automatic::Failed
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn for_url(_url: &str) -> Option<String> {
        None
    }
}

/// `host:port` for HTTPS requests to `url`, or None for a direct connection.
pub fn for_url(url: &str) -> Option<String> {
    imp::for_url(url)
}

#[allow(dead_code)]
fn pick(list: &str) -> Option<String> {
    let entries: Vec<&str> = list
        .split([';', ' '])
        .map(str::trim)
        .filter(|e| {
            !e.is_empty() && !e.eq_ignore_ascii_case("DIRECT") && !e.eq_ignore_ascii_case("PROXY")
        })
        .collect();
    let scheme = |name: &str| entries.iter().find_map(|e| e.strip_prefix(name));
    scheme("https=")
        .or_else(|| entries.iter().copied().find(|e| !e.contains('=')))
        .or_else(|| scheme("http="))
        .map(|p| {
            p.trim_start_matches("http://")
                .trim_start_matches("https://")
                .to_string()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_https_or_plain_proxy() {
        assert_eq!(
            pick("http=a:80;https=b:443").as_deref(),
            Some("b:443")
        );
        assert_eq!(pick("PROXY 10.0.0.1:8080").as_deref(), Some("10.0.0.1:8080"));
        assert_eq!(pick("DIRECT"), None);
    }
}
