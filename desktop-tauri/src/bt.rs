//! RFCOMM link to the buds. Windows: Winsock Bluetooth, built into Windows (no driver, no service).
//! Linux: BlueZ (D-Bus for the paired list, kernel RFCOMM socket, channel from the buds' SDP record).

use buds_core::driver::{Brand, OPPO_SERVICES, PLAIN_SPP};

pub struct Device {
    pub addr: u64,
    pub name: String,
    /// The system has an ACL link to it (audio connected).
    pub connected: bool,
    /// The brand from the system's cached service list and the name (`Brand::detect`). None: no brand claims it.
    pub brand: Option<Brand>,
}

pub use imp::{bring_up, paired, Link};

/// A link to buds of `brand`. OPPO asks the SDP server for each of its services in turn (`connect_oppo`). The other
/// brands take the channel of the first of their services in the buds' SDP records ([listed_channel]).
pub fn connect(addr: u64, brand: Brand) -> Result<Link, String> {
    match brand {
        Brand::Oppo => imp::connect_oppo(addr),
        _ => imp::connect_listed(addr, brand),
    }
}

/// The Bluetooth base UUID: a 16- or 32-bit UUID `x` is `x << 96 | BASE_UUID`.
const BASE_UUID: u128 = 0x0000_0000_0000_1000_8000_0080_5F9B_34FB;
const RFCOMM_UUID: u128 = 0x0003 << 96 | BASE_UUID;

/// An SDP data element (Bluetooth Core, Vol 3, Part B, 3).
#[derive(Debug, PartialEq)]
enum El { Uint(u64), Uuid(u128), Seq(Vec<El>), Other }

/// The data element at the start of `b`, and the bytes after it. None: the bytes are not a whole element.
fn element(b: &[u8]) -> Option<(El, &[u8])> {
    let (&h, rest) = b.split_first()?;
    let (ty, size) = (h >> 3, h & 7);
    let (len, rest) = match size {
        _ if ty == 0 => (0, rest),
        0..=4 => (1usize << size, rest),
        5 => (*rest.first()? as usize, rest.get(1..)?),
        6 => (u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize, rest.get(2..)?),
        _ => (u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize, rest.get(4..)?),
    };
    let (v, after) = (rest.get(..len)?, &rest[len..]);
    let num = || v.iter().fold(0u128, |a, &x| a << 8 | x as u128);
    let el = match ty {
        1 if len <= 8 => El::Uint(num() as u64),
        3 if len == 2 || len == 4 => El::Uuid(num() << 96 | BASE_UUID),
        3 if len == 16 => El::Uuid(num()),
        6 | 7 => {
            let (mut items, mut r) = (Vec::new(), v);
            while !r.is_empty() {
                let (e, next) = element(r)?;
                items.push(e);
                r = next;
            }
            El::Seq(items)
        }
        _ => El::Other,
    };
    Some((el, after))
}

/// One SDP service record: its service classes (attribute 0x0001) and its RFCOMM channel (attribute 0x0004).
#[derive(Debug, PartialEq)]
pub struct Service { pub classes: Vec<u128>, pub channel: Option<u8> }

fn service(attrs: &[El]) -> Service {
    let mut s = Service { classes: Vec::new(), channel: None };
    for pair in attrs.chunks(2) {
        match pair {
            [El::Uint(1), El::Seq(c)] => s.classes = c.iter().filter_map(|e| match e { El::Uuid(u) => Some(*u), _ => None }).collect(),
            [El::Uint(4), El::Seq(p)] => s.channel = p.iter().find_map(|e| match e {
                El::Seq(l) => match l.as_slice() { [El::Uuid(RFCOMM_UUID), El::Uint(ch), ..] => Some(*ch as u8), _ => None },
                _ => None,
            }),
            _ => {}
        }
    }
    s
}

/// The records in `b`: a sequence of records (a ServiceSearchAttribute answer) or one record (a Windows lookup result).
fn services(b: &[u8]) -> Vec<Service> {
    match element(b) {
        Some((El::Seq(items), _)) if items.iter().all(|e| matches!(e, El::Seq(_))) =>
            items.iter().filter_map(|r| match r { El::Seq(a) => Some(service(a)), _ => None }).collect(),
        Some((El::Seq(attrs), _)) => vec![service(&attrs)],
        _ => Vec::new(),
    }
}

/// The RFCOMM channel of `brand`'s protocol in the SDP records: the first of [`Brand::services`] that a record has.
fn listed_channel(list: &[Service], brand: Brand) -> Option<u8> {
    let offered: Vec<u128> = list.iter().flat_map(|s| s.classes.iter().copied()).collect();
    brand.services(&offered).into_iter().find_map(|u| list.iter().find(|s| s.classes.contains(&u)).and_then(|s| s.channel))
}

#[cfg(windows)]
mod imp {
    use super::{listed_channel, services, Brand, Device, OPPO_SERVICES, PLAIN_SPP};
    use std::mem::{size_of, zeroed};
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::Bluetooth::*;
    use windows_sys::Win32::Networking::WinSock::*;

    pub struct Link(SOCKET);

    impl Drop for Link {
        fn drop(&mut self) { unsafe { closesocket(self.0); } }
    }

    fn err(what: &str) -> String { format!("{what}: WSA error {}", unsafe { WSAGetLastError() }) }

    impl Link {
        /// Ok(0) on timeout (50 ms), Err when the link is gone.
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            let n = unsafe { recv(self.0, buf.as_mut_ptr(), buf.len() as i32, 0) };
            if n > 0 { return Ok(n as usize); }
            if n == 0 { return Err("closed by the buds".into()); }
            if unsafe { WSAGetLastError() } == WSAETIMEDOUT { Ok(0) } else { Err(err("recv")) }
        }

        pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
            let n = unsafe { send(self.0, data.as_ptr(), data.len() as i32, 0) };
            if n == data.len() as i32 { Ok(()) } else { Err(err("send")) }
        }
    }

    /// Devices paired with Windows.
    pub fn paired() -> Vec<Device> {
        let mut out = Vec::new();
        unsafe {
            let mut params: BLUETOOTH_DEVICE_SEARCH_PARAMS = zeroed();
            params.dwSize = size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32;
            params.fReturnAuthenticated = 1;
            params.fReturnRemembered = 1;
            params.fReturnConnected = 1;
            let mut info: BLUETOOTH_DEVICE_INFO = zeroed();
            info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
            let h = BluetoothFindFirstDevice(&params, &mut info);
            if h.is_null() { return out; }
            loop {
                let name = &info.szName;
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                // The services Windows set up for it; a vendor service it has no driver for may be missing,
                // so a device that answered once is also remembered (`session`).
                let mut guids: [GUID; 32] = zeroed();
                let mut count = guids.len() as u32;
                let listed = BluetoothEnumerateInstalledServices(std::ptr::null_mut(), &info, &mut count, guids.as_mut_ptr()) == 0;
                let uuids: Vec<u128> = if listed { guids[..count.min(32) as usize].iter().map(guid_u128).collect() } else { Vec::new() };
                out.push(Device {
                    addr: info.Address.Anonymous.ullLong,
                    name: String::from_utf16_lossy(&name[..len]),
                    connected: info.fConnected != 0,
                    brand: Brand::detect(&uuids, &String::from_utf16_lossy(&name[..len])),
                });
                if BluetoothFindNextDevice(h, &mut info) == 0 { break; }
            }
            BluetoothFindDeviceClose(h);
        }
        out
    }

    /// Ask Windows to connect the audio of paired buds (music and calls). Returns at once; the link comes later.
    pub fn bring_up(addr: u64) {
        unsafe {
            let mut info: BLUETOOTH_DEVICE_INFO = zeroed();
            info.dwSize = size_of::<BLUETOOTH_DEVICE_INFO>() as u32;
            info.Address.Anonymous.ullLong = addr;
            for uuid in [0x0000110B_0000_1000_8000_00805F9B34FB_u128, 0x0000111E_0000_1000_8000_00805F9B34FB] {
                BluetoothSetServiceState(std::ptr::null_mut(), &info, &GUID::from_u128(uuid), BLUETOOTH_SERVICE_ENABLE);
            }
        }
    }

    fn guid_u128(g: &GUID) -> u128 {
        (g.data1 as u128) << 96 | (g.data2 as u128) << 80 | (g.data3 as u128) << 64 | u64::from_be_bytes(g.data4) as u128
    }

    /// The error is the WSA code and the text.
    fn connect_uuid(addr: u64, uuid: u128) -> Result<Link, (i32, String)> { connect_at(addr, uuid, 0) }

    /// A connect to the service `uuid` (port 0: Windows looks the channel up over SDP), or to the RFCOMM channel `port`.
    fn connect_at(addr: u64, uuid: u128, port: u32) -> Result<Link, (i32, String)> {
        wsa_start();
        unsafe {
            let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
            if s == INVALID_SOCKET { return Err((WSAGetLastError(), err("socket"))); }
            let link = Link(s);
            let mut sa: SOCKADDR_BTH = zeroed();
            sa.addressFamily = AF_BTH;
            sa.btAddr = addr;
            sa.serviceClassId = GUID::from_u128(uuid);
            sa.port = port;
            if windows_sys::Win32::Networking::WinSock::connect(s, &sa as *const _ as *const SOCKADDR, size_of::<SOCKADDR_BTH>() as i32) != 0 {
                return Err((WSAGetLastError(), err("connect")));
            }
            let timeout: u32 = 50;
            setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &timeout as *const _ as *const u8, 4);
            Ok(link)
        }
    }

    fn wsa_start() {
        static WSA: std::sync::Once = std::sync::Once::new();
        WSA.call_once(|| unsafe {
            let mut wsa: WSADATA = zeroed();
            WSAStartup(0x0202, &mut wsa);
        });
    }

    /// Every SDP record of the buds, read from the buds now (not from the cache).
    fn sdp_records(addr: u64) -> Result<Vec<super::Service>, String> {
        wsa_start();
        let b = addr.to_be_bytes();
        let mut ctx: Vec<u16> = format!("({:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X})", b[2], b[3], b[4], b[5], b[6], b[7])
            .encode_utf16().chain([0]).collect();
        // Every record that uses L2CAP: all of them.
        let mut class = GUID::from_u128(0x0100 << 96 | super::BASE_UUID);
        let mut out = Vec::new();
        unsafe {
            let mut q: WSAQUERYSETW = zeroed();
            q.dwSize = size_of::<WSAQUERYSETW>() as u32;
            q.dwNameSpace = NS_BTH;
            q.lpServiceClassId = &mut class;
            q.lpszContext = ctx.as_mut_ptr();
            let mut h = std::ptr::null_mut();
            if WSALookupServiceBeginW(&q, LUP_FLUSHCACHE | LUP_RETURN_BLOB, &mut h) != 0 { return Err(err("sdp lookup")); }
            // 8-byte aligned room for the result struct and its record.
            let mut buf = vec![0u64; 2048];
            loop {
                let mut len = (buf.len() * 8) as u32;
                let r = buf.as_mut_ptr() as *mut WSAQUERYSETW;
                if WSALookupServiceNextW(h, LUP_RETURN_BLOB, &mut len, r) != 0 {
                    // WSA_E_NO_MORE ends the list; any other error leaves it incomplete.
                    let code = WSAGetLastError();
                    if code == WSA_E_NO_MORE || code == WSAENOMORE { break; }
                    WSALookupServiceEnd(h);
                    return Err(format!("sdp lookup next: WSA error {code}"));
                }
                let blob = (*r).lpBlob;
                if !blob.is_null() && !(*blob).pBlobData.is_null() {
                    out.extend(services(std::slice::from_raw_parts((*blob).pBlobData, (*blob).cbSize as usize)));
                }
            }
            WSALookupServiceEnd(h);
        }
        Ok(out)
    }

    /// The link on the channel from the buds' SDP records ([listed_channel]).
    pub fn connect_listed(addr: u64, brand: Brand) -> Result<Link, String> {
        let list = sdp_records(addr)?;
        let channel = listed_channel(&list, brand).ok_or_else(|| format!("no {} service in {} SDP records", brand.id(), list.len()))?;
        connect_at(addr, 0, channel as u32).map_err(|(_, e)| e)
    }

    pub fn connect_oppo(addr: u64) -> Result<Link, String> {
        let mut last = String::new();
        let mut offered = false;
        for uuid in OPPO_SERVICES {
            match connect_uuid(addr, uuid) {
                Ok(l) => return Ok(l),
                Err((code, e)) => {
                    // WSAEADDRNOTAVAIL: the SDP lookup found no such service on the buds.
                    offered |= code != WSAEADDRNOTAVAIL;
                    last = e;
                }
            }
        }
        if offered { return Err(last); }
        connect_uuid(addr, PLAIN_SPP).map_err(|(_, e)| e)
    }
}

/// Linux: BlueZ's D-Bus API for the paired list, kernel sockets for the rest. The RFCOMM channel comes
/// from the buds' own SDP record (one ServiceSearchAttribute request over L2CAP), so nothing is
/// registered with bluetoothd and no daemon or async runtime is involved.
#[cfg(target_os = "linux")]
mod imp {
    use super::{listed_channel, services, Brand, Device, OPPO_SERVICES, PLAIN_SPP};
    use dbus::arg::{prop_cast, PropMap};
    use dbus::blocking::stdintf::org_freedesktop_dbus::ObjectManager;
    use std::mem::size_of;
    use std::time::Duration;

    const AF_BLUETOOTH: i32 = 31;
    const BTPROTO_L2CAP: i32 = 0;
    const BTPROTO_RFCOMM: i32 = 3;
    const SDP_PSM: u16 = 1;

    #[repr(C)]
    struct SockaddrRc { family: u16, bdaddr: [u8; 6], channel: u8 }

    #[repr(C)]
    struct SockaddrL2 { family: u16, psm: u16, bdaddr: [u8; 6], cid: u16, bdaddr_type: u8 }

    pub struct Link(i32);

    impl Drop for Link {
        fn drop(&mut self) { unsafe { libc::close(self.0); } }
    }

    fn err(what: &str) -> String { format!("{what}: {}", std::io::Error::last_os_error()) }

    impl Link {
        /// Ok(0) on timeout (50 ms), Err when the link is gone.
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            let n = unsafe { libc::recv(self.0, buf.as_mut_ptr().cast(), buf.len(), 0) };
            if n > 0 { return Ok(n as usize); }
            if n == 0 { return Err("closed by the buds".into()); }
            match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::EINTR) => Ok(0),
                _ => Err(err("recv")),
            }
        }

        pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
            let n = unsafe { libc::send(self.0, data.as_ptr().cast(), data.len(), libc::MSG_NOSIGNAL) };
            if n == data.len() as isize { Ok(()) } else { Err(err("send")) }
        }
    }

    /// Devices paired with BlueZ (any adapter).
    pub fn paired() -> Vec<Device> {
        let Ok(conn) = dbus::blocking::Connection::new_system() else { return Vec::new() };
        let proxy = conn.with_proxy("org.bluez", "/", Duration::from_secs(2));
        let Ok(objects) = proxy.get_managed_objects() else { return Vec::new() };
        let mut out = Vec::new();
        for ifaces in objects.values() {
            let Some(dev) = ifaces.get("org.bluez.Device1") else { continue };
            if !flag(dev, "Paired") { continue; }
            let Some(addr) = prop_cast::<String>(dev, "Address").and_then(|a| parse_addr(a)) else { continue };
            let name = prop_cast::<String>(dev, "Alias").or_else(|| prop_cast(dev, "Name")).cloned().unwrap_or_default();
            // BlueZ's cached SDP result: the services the device offered when it was paired.
            let uuids: Vec<u128> = prop_cast::<Vec<String>>(dev, "UUIDs").into_iter().flatten().filter_map(|u| uuid_of(u)).collect();
            let brand = Brand::detect(&uuids, &name);
            out.push(Device { addr, name, connected: flag(dev, "Connected"), brand });
        }
        out
    }

    /// Ask BlueZ to connect the audio of paired buds. Blocks until BlueZ answers or 10 s pass.
    pub fn bring_up(addr: u64) {
        let Ok(conn) = dbus::blocking::Connection::new_system() else { return };
        let Ok(objects) = conn.with_proxy("org.bluez", "/", Duration::from_secs(2)).get_managed_objects() else { return };
        for (path, ifaces) in objects {
            let Some(dev) = ifaces.get("org.bluez.Device1") else { continue };
            if prop_cast::<String>(dev, "Address").and_then(|a| parse_addr(a)) != Some(addr) { continue }
            let _: Result<(), _> = conn.with_proxy("org.bluez", path, Duration::from_secs(10)).method_call("org.bluez.Device1", "Connect", ());
            return;
        }
    }

    /// "0000079a-d102-11e1-9b23-00025b00a5a5" (BlueZ's form, any case, braces or not) as a number.
    fn uuid_of(s: &str) -> Option<u128> {
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        u128::from_str_radix(&hex, 16).ok()
    }

    #[cfg(test)]
    fn is_vendor_uuid(s: &str) -> bool { uuid_of(s).is_some_and(|u| OPPO_SERVICES.contains(&u)) }

    fn flag(dev: &PropMap, key: &str) -> bool { prop_cast::<bool>(dev, key).copied().unwrap_or(false) }

    /// "01:02:03:04:05:06" -> 0x010203040506, the same number Windows uses.
    fn parse_addr(s: &str) -> Option<u64> {
        let hex: String = s.split(':').collect();
        if hex.len() != 12 { return None; }
        u64::from_str_radix(&hex, 16).ok()
    }

    /// bdaddr_t is little-endian: the last byte of the printed address first.
    fn bdaddr(addr: u64) -> [u8; 6] {
        let b = addr.to_le_bytes();
        [b[0], b[1], b[2], b[3], b[4], b[5]]
    }

    fn set_timeout(fd: i32, ms: i64) {
        let tv = libc::timeval { tv_sec: ms / 1000, tv_usec: (ms % 1000) * 1000 };
        let p = &tv as *const libc::timeval as *const libc::c_void;
        let len = size_of::<libc::timeval>() as libc::socklen_t;
        unsafe {
            libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_RCVTIMEO, p, len);
            libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_SNDTIMEO, p, len);
        }
    }

    /// The RFCOMM channel of the service `uuid`, from the buds' SDP server. None: the buds have no such service.
    fn sdp_channel(addr: u64, uuid: u128) -> Result<Option<u8>, String> {
        let mut pattern = vec![0x35, 17, 0x1C];
        pattern.extend_from_slice(&uuid.to_be_bytes());
        // ProtocolDescriptorList holds ( RFCOMM uuid16 0x0003, uint8 channel ).
        let attrs = sdp_search(addr, &pattern, &[0x35, 0x03, 0x09, 0x00, 0x04])?;
        Ok(attrs.windows(5).find(|w| w[..4] == [0x19, 0x00, 0x03, 0x08]).map(|w| w[4]))
    }

    /// The link on the channel from the buds' SDP records ([listed_channel]).
    pub fn connect_listed(addr: u64, brand: Brand) -> Result<Link, String> {
        // Every record that uses L2CAP (all of them); attributes 0x0001 to 0x0004.
        let data = sdp_search(addr, &[0x35, 0x03, 0x19, 0x01, 0x00], &[0x35, 0x05, 0x0A, 0x00, 0x01, 0x00, 0x04])?;
        let list = services(&data);
        let channel = listed_channel(&list, brand).ok_or_else(|| format!("no {} service in {} SDP records", brand.id(), list.len()))?;
        connect_channel(addr, channel)
    }

    /// One ServiceSearchAttributeRequest: the search `pattern` and the `attrs` list, both as data element sequences.
    /// Returns the attribute lists of every record found.
    fn sdp_search(addr: u64, pattern: &[u8], attr_list: &[u8]) -> Result<Vec<u8>, String> {
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_SEQPACKET, BTPROTO_L2CAP) };
        if fd < 0 { return Err(err("sdp socket")); }
        let _sock = Link(fd); // closes it on return
        set_timeout(fd, 5000);
        let sa = SockaddrL2 { family: AF_BLUETOOTH as u16, psm: SDP_PSM.to_le(), bdaddr: bdaddr(addr), cid: 0, bdaddr_type: 0 };
        if unsafe { libc::connect(fd, &sa as *const _ as *const libc::sockaddr, size_of::<SockaddrL2>() as u32) } != 0 {
            return Err(err("sdp connect"));
        }
        // Pattern, max bytes, attributes; repeated with the continuation state until the server sends none.
        let mut attrs = Vec::new();
        let mut cont: Vec<u8> = vec![0];
        for tid in 1u16..=16 {
            let mut p = pattern.to_vec();
            p.extend_from_slice(&[0xFF, 0xFF]);
            p.extend_from_slice(attr_list);
            p.extend_from_slice(&cont);
            let mut pdu = vec![0x06];
            pdu.extend_from_slice(&tid.to_be_bytes());
            pdu.extend_from_slice(&(p.len() as u16).to_be_bytes());
            pdu.extend_from_slice(&p);
            if unsafe { libc::send(fd, pdu.as_ptr().cast(), pdu.len(), libc::MSG_NOSIGNAL) } != pdu.len() as isize {
                return Err(err("sdp send"));
            }
            let mut buf = [0u8; 1024];
            let n = unsafe { libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), 0) };
            if n < 7 { return Err(if n < 0 { err("sdp recv") } else { "sdp: short reply".into() }); }
            let r = &buf[..n as usize];
            if r[0] != 0x07 { return Err(format!("sdp: error reply {:02X?}", r)); }
            let count = u16::from_be_bytes([r[5], r[6]]) as usize;
            let Some(chunk) = r.get(7..7 + count) else { return Err("sdp: bad length".into()) };
            attrs.extend_from_slice(chunk);
            let rest = &r[7 + count..];
            if rest.is_empty() || rest[0] == 0 { break; }
            cont = rest.to_vec();
        }
        Ok(attrs)
    }

    fn connect_channel(addr: u64, channel: u8) -> Result<Link, String> {
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_STREAM, BTPROTO_RFCOMM) };
        if fd < 0 { return Err(err("socket")); }
        let link = Link(fd);
        let sa = SockaddrRc { family: AF_BLUETOOTH as u16, bdaddr: bdaddr(addr), channel };
        if unsafe { libc::connect(fd, &sa as *const _ as *const libc::sockaddr, size_of::<SockaddrRc>() as u32) } != 0 {
            return Err(err(&format!("connect channel {channel}")));
        }
        set_timeout(fd, 50);
        Ok(link)
    }

    pub fn connect_oppo(addr: u64) -> Result<Link, String> {
        let mut last = String::new();
        // An SDP error leaves the service list unknown: it counts as offered.
        let mut offered = false;
        for uuid in OPPO_SERVICES {
            match sdp_channel(addr, uuid) {
                Ok(Some(channel)) => {
                    offered = true;
                    match connect_channel(addr, channel) {
                        Ok(l) => return Ok(l),
                        Err(e) => last = e,
                    }
                }
                Ok(None) => last = format!("no RFCOMM service {uuid:032X}"),
                Err(e) => { offered = true; last = e; }
            }
        }
        if offered { return Err(last); }
        match sdp_channel(addr, PLAIN_SPP)? {
            Some(channel) => connect_channel(addr, channel),
            None => Err(format!("{last}, no plain SPP service")),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn vendor_uuids() {
            assert!(is_vendor_uuid("0000079a-d102-11e1-9b23-00025b00a5a5"));
            assert!(is_vendor_uuid("{00001107-D102-11E1-9B23-00025B00A5A5}"));
            assert!(!is_vendor_uuid("0000110b-0000-1000-8000-00805f9b34fb"));
        }

        #[test]
        fn address_round_trip() {
            let a = parse_addr("01:02:03:04:05:06").unwrap();
            assert_eq!(a, 0x010203040506);
            assert_eq!(bdaddr(a), [0x06, 0x05, 0x04, 0x03, 0x02, 0x01]);
        }

        /// Needs connected buds: `cargo test live_battery -- --ignored --nocapture`.
        #[test]
        #[ignore]
        fn live_battery() {
            let devices = paired();
            for d in &devices { println!("{:012X} {} connected={} brand={:?}", d.addr, d.name, d.connected, d.brand); }
            let d = devices.iter().find(|d| d.connected && d.brand == Some(Brand::Oppo)).expect("no connected buds");
            for uuid in OPPO_SERVICES { println!("SDP {uuid:032X}: {:?}", sdp_channel(d.addr, uuid)); }
            let mut link = connect_oppo(d.addr).expect("connect");
            link.write(&[0xAA, 0x07, 0x00, 0x00, 0x06, 0x01, 0x01, 0x00, 0x00]).unwrap();
            let mut buf = [0u8; 256];
            for _ in 0..40 {
                let n = link.read(&mut buf).unwrap();
                if n > 0 { println!("RX {:02X?}", &buf[..n]); }
                if buf[..n].windows(2).any(|w| w == [0x06, 0x81]) { return; }
            }
            panic!("no battery reply (0x8106)");
        }
    }
}

#[cfg(test)]
mod sdp_tests {
    use super::*;

    /// One record: classes [uuid128], protocols [[L2CAP], [RFCOMM, channel]].
    fn record(class: u128, channel: u8) -> Vec<u8> {
        let mut r = vec![0x09, 0x00, 0x01, 0x35, 17, 0x1C];
        r.extend_from_slice(&class.to_be_bytes());
        r.extend_from_slice(&[0x09, 0x00, 0x04, 0x35, 0x0C, 0x35, 0x03, 0x19, 0x01, 0x00, 0x35, 0x05, 0x19, 0x00, 0x03, 0x08, channel]);
        let mut out = vec![0x35, r.len() as u8];
        out.extend(r);
        out
    }

    fn answer(records: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = records.concat();
        let mut out = vec![0x36];
        out.extend_from_slice(&(body.len() as u16).to_be_bytes());
        out.extend(body);
        out
    }

    const A40: u128 = 0x0CF12D31_FAC3_4553_BD80_D6832E7B3936;

    #[test]
    fn vendor_service_wins_over_spp() {
        let list = services(&answer(&[record(PLAIN_SPP, 1), record(A40, 12)]));
        assert_eq!(list, vec![Service { classes: vec![PLAIN_SPP], channel: Some(1) }, Service { classes: vec![A40], channel: Some(12) }]);
        assert_eq!(listed_channel(&list, Brand::Soundcore), Some(12));
    }

    #[test]
    fn plain_spp_without_a_vendor_service() {
        assert_eq!(listed_channel(&services(&answer(&[record(PLAIN_SPP, 3)])), Brand::Soundcore), Some(3));
        assert_eq!(listed_channel(&services(&answer(&[])), Brand::Soundcore), None);
    }

    #[test]
    fn one_record_as_windows_gives_it() {
        assert_eq!(listed_channel(&services(&record(A40, 5)), Brand::Soundcore), Some(5));
    }

    #[test]
    fn short_bytes_are_no_record() {
        assert!(services(&[0x35, 0x09, 0x09]).is_empty());
    }
}

/// macOS: IOBluetooth through a small Objective-C bridge (`bt_macos.m`) on its own run loop thread.
#[cfg(target_os = "macos")]
mod imp {
    use super::{Brand, Device, OPPO_SERVICES, PLAIN_SPP};
    use std::ffi::{c_char, c_int, c_void, CStr};

    /// One paired device from the bridge: the service class UUIDs of its cached SDP records, 16 bytes each.
    #[repr(C)]
    struct QBBtDevice {
        addr: u64,
        name: *mut c_char,
        connected: bool,
        uuids: *mut u8,
        uuid_count: usize,
    }

    extern "C" {
        fn qb_bt_paired(out_devices: *mut *mut QBBtDevice) -> usize;
        fn qb_bt_free_paired(devices: *mut QBBtDevice, count: usize);
        fn qb_bt_services(addr: u64, out: *mut *mut u8) -> usize;
        fn qb_bt_free_bytes(p: *mut u8);
        fn qb_bt_bring_up(addr: u64);
        fn qb_bt_connect(addr: u64, uuids_16be: *const u8, count: usize, fallback_16be: *const u8, out_err: *mut *mut c_char) -> *mut c_void;
        fn qb_bt_read(handle: *mut c_void, buf: *mut u8, len: usize, timeout_ms: c_int, out_err: *mut *mut c_char) -> c_int;
        fn qb_bt_write(handle: *mut c_void, data: *const u8, len: usize, out_err: *mut *mut c_char) -> c_int;
        fn qb_bt_close(handle: *mut c_void);
        fn qb_bt_free_str(s: *mut c_char);
    }

    pub struct Link(*mut c_void);

    // SAFETY: the bridge serializes every read, write and close (`NSCondition` and its own IOBluetooth thread).
    unsafe impl Send for Link {}

    impl Drop for Link {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { qb_bt_close(self.0); }
                self.0 = std::ptr::null_mut();
            }
        }
    }

    unsafe fn take_err(ptr: *mut c_char, fallback: &str) -> String {
        if ptr.is_null() { return fallback.into(); }
        let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        qb_bt_free_str(ptr);
        s
    }

    impl Link {
        /// Ok(0) on a timeout (50 ms), Err when the link is gone.
        pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
            let mut err_ptr: *mut c_char = std::ptr::null_mut();
            let n = unsafe { qb_bt_read(self.0, buf.as_mut_ptr(), buf.len(), 50, &mut err_ptr) };
            if n >= 0 { Ok(n as usize) } else { Err(unsafe { take_err(err_ptr, "recv failed") }) }
        }

        pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
            let mut err_ptr: *mut c_char = std::ptr::null_mut();
            let rc = unsafe { qb_bt_write(self.0, data.as_ptr(), data.len(), &mut err_ptr) };
            if rc == 0 { Ok(()) } else { Err(unsafe { take_err(err_ptr, "send failed") }) }
        }
    }

    /// 16-byte big-endian UUIDs as numbers.
    unsafe fn uuids(p: *const u8, n: usize) -> Vec<u128> {
        if p.is_null() { return Vec::new(); }
        std::slice::from_raw_parts(p, n * 16).chunks_exact(16)
            .map(|c| u128::from_be_bytes(c.try_into().expect("16 bytes"))).collect()
    }

    pub fn paired() -> Vec<Device> {
        let mut ptr: *mut QBBtDevice = std::ptr::null_mut();
        let count = unsafe { qb_bt_paired(&mut ptr) };
        if ptr.is_null() { return Vec::new(); }
        let out = unsafe { std::slice::from_raw_parts(ptr, count) }.iter().map(|d| {
            let name = if d.name.is_null() { String::new() } else { unsafe { CStr::from_ptr(d.name) }.to_string_lossy().into_owned() };
            let brand = Brand::detect(&unsafe { uuids(d.uuids, d.uuid_count) }, &name);
            Device { addr: d.addr, name, connected: d.connected, brand }
        }).collect();
        unsafe { qb_bt_free_paired(ptr, count); }
        out
    }

    pub fn bring_up(addr: u64) {
        unsafe { qb_bt_bring_up(addr); }
    }

    /// A link on the first of `wanted` that opens; `fallback` only when the buds offer none of them.
    fn open(addr: u64, wanted: &[u128], fallback: Option<u128>) -> Result<Link, String> {
        let bytes: Vec<u8> = wanted.iter().flat_map(|u| u.to_be_bytes()).collect();
        let fb = fallback.map(u128::to_be_bytes);
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let handle = unsafe {
            qb_bt_connect(addr, bytes.as_ptr(), wanted.len(), fb.as_ref().map_or(std::ptr::null(), |b| b.as_ptr()), &mut err_ptr)
        };
        if handle.is_null() { Err(unsafe { take_err(err_ptr, "connect failed") }) } else { Ok(Link(handle)) }
    }

    /// OPPO: its two services, plain SPP only when the buds offer neither (issue #49), as on Linux.
    pub fn connect_oppo(addr: u64) -> Result<Link, String> { open(addr, &OPPO_SERVICES, Some(PLAIN_SPP)) }

    /// Another brand: its services from a fresh SDP query (`Brand::services`).
    pub fn connect_listed(addr: u64, brand: Brand) -> Result<Link, String> {
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let n = unsafe { qb_bt_services(addr, &mut ptr) };
        let offered = unsafe { uuids(ptr, n) };
        unsafe { qb_bt_free_bytes(ptr); }
        let wanted = brand.services(&offered);
        open(addr, &wanted, None).map_err(|e| format!("{e} ({} service)", brand.id()))
    }
}
