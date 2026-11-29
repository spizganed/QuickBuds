//! RFCOMM link to the buds. Windows: Winsock Bluetooth, built into Windows (no driver, no service).
//! Linux: BlueZ (D-Bus for the paired list, kernel RFCOMM socket, channel from the buds' SDP record).

/// 079A first: the one Buds 4 answers. 1107 for other models.
const SPP_UUIDS: [u128; 2] = [
    0x0000079A_D102_11E1_9B23_00025B00A5A5,
    0x00001107_D102_11E1_9B23_00025B00A5A5,
];

/// Plain SPP. A connect tries it last, and only when the buds offer neither of [SPP_UUIDS]: some
/// realme buds carry the protocol here (issue #49). On OnePlus and OPPO buds it carries other frames.
const PLAIN_SPP: u128 = 0x00001101_0000_1000_8000_00805F9B34FB;

pub struct Device {
    pub addr: u64,
    pub name: String,
    /// The system has an ACL link to it (audio connected).
    pub connected: bool,
    /// It offers one of [SPP_UUIDS] (the system's cached service list): the vendor's control service.
    pub vendor: bool,
}

pub use imp::{bring_up, connect, paired, Link};

#[cfg(windows)]
mod imp {
    use super::{Device, PLAIN_SPP, SPP_UUIDS};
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
                let vendor = BluetoothEnumerateInstalledServices(std::ptr::null_mut(), &info, &mut count, guids.as_mut_ptr()) == 0
                    && guids[..count.min(32) as usize].iter().any(|g| SPP_UUIDS.contains(&guid_u128(g)));
                out.push(Device {
                    addr: info.Address.Anonymous.ullLong,
                    name: String::from_utf16_lossy(&name[..len]),
                    connected: info.fConnected != 0,
                    vendor,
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
    fn connect_uuid(addr: u64, uuid: u128) -> Result<Link, (i32, String)> {
        unsafe {
            let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
            if s == INVALID_SOCKET { return Err((WSAGetLastError(), err("socket"))); }
            let link = Link(s);
            let mut sa: SOCKADDR_BTH = zeroed();
            sa.addressFamily = AF_BTH;
            sa.btAddr = addr;
            sa.serviceClassId = GUID::from_u128(uuid); // port 0: Windows looks the channel up over SDP
            if windows_sys::Win32::Networking::WinSock::connect(s, &sa as *const _ as *const SOCKADDR, size_of::<SOCKADDR_BTH>() as i32) != 0 {
                return Err((WSAGetLastError(), err("connect")));
            }
            let timeout: u32 = 50;
            setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &timeout as *const _ as *const u8, 4);
            Ok(link)
        }
    }

    pub fn connect(addr: u64) -> Result<Link, String> {
        static WSA: std::sync::Once = std::sync::Once::new();
        WSA.call_once(|| unsafe {
            let mut wsa: WSADATA = zeroed();
            WSAStartup(0x0202, &mut wsa);
        });
        let mut last = String::new();
        let mut offered = false;
        for uuid in SPP_UUIDS {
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
    use super::{Device, PLAIN_SPP, SPP_UUIDS};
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
            let vendor = prop_cast::<Vec<String>>(dev, "UUIDs").is_some_and(|u| u.iter().any(|u| is_vendor_uuid(u)));
            out.push(Device { addr, name, connected: flag(dev, "Connected"), vendor });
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

    /// "0000079a-d102-11e1-9b23-00025b00a5a5" (BlueZ's form, any case) is one of [SPP_UUIDS].
    fn is_vendor_uuid(s: &str) -> bool {
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        u128::from_str_radix(&hex, 16).is_ok_and(|u| SPP_UUIDS.contains(&u))
    }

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
        let fd = unsafe { libc::socket(AF_BLUETOOTH, libc::SOCK_SEQPACKET, BTPROTO_L2CAP) };
        if fd < 0 { return Err(err("sdp socket")); }
        let _sock = Link(fd); // closes it on return
        set_timeout(fd, 5000);
        let sa = SockaddrL2 { family: AF_BLUETOOTH as u16, psm: SDP_PSM.to_le(), bdaddr: bdaddr(addr), cid: 0, bdaddr_type: 0 };
        if unsafe { libc::connect(fd, &sa as *const _ as *const libc::sockaddr, size_of::<SockaddrL2>() as u32) } != 0 {
            return Err(err("sdp connect"));
        }
        // ServiceSearchAttributeRequest: pattern = [uuid128], max bytes, attributes = [0x0004
        // ProtocolDescriptorList]; repeated with the continuation state until the server sends none.
        let mut attrs = Vec::new();
        let mut cont: Vec<u8> = vec![0];
        for tid in 1u16..=16 {
            let mut p = vec![0x35, 17, 0x1C];
            p.extend_from_slice(&uuid.to_be_bytes());
            p.extend_from_slice(&[0xFF, 0xFF, 0x35, 0x03, 0x09, 0x00, 0x04]);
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
        // ProtocolDescriptorList holds ( RFCOMM uuid16 0x0003, uint8 channel ).
        Ok(attrs.windows(5).find(|w| w[..4] == [0x19, 0x00, 0x03, 0x08]).map(|w| w[4]))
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

    pub fn connect(addr: u64) -> Result<Link, String> {
        let mut last = String::new();
        // An SDP error leaves the service list unknown: it counts as offered.
        let mut offered = false;
        for uuid in SPP_UUIDS {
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
            for d in &devices { println!("{:012X} {} connected={} vendor={}", d.addr, d.name, d.connected, d.vendor); }
            let d = devices.iter().find(|d| d.connected && d.vendor).expect("no connected buds");
            for uuid in SPP_UUIDS { println!("SDP {uuid:032X}: {:?}", sdp_channel(d.addr, uuid)); }
            let mut link = connect(d.addr).expect("connect");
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

/// macOS: IOBluetooth via a small Objective-C bridge (`bt_macos.m`) running on a dedicated RunLoop thread.
#[cfg(target_os = "macos")]
mod imp {
    use super::{Device, PLAIN_SPP, SPP_UUIDS};
    use std::ffi::{c_char, c_int, c_void, CStr};

    #[repr(C)]
    struct QBBtDevice {
        addr: u64,
        name: *mut c_char,
        connected: bool,
        vendor: bool,
    }

    extern "C" {
        fn qb_bt_paired(vendor_uuids_16be: *const u8, vendor_count: usize, out_devices: *mut *mut QBBtDevice) -> usize;
        fn qb_bt_free_paired(devices: *mut QBBtDevice, count: usize);
        fn qb_bt_bring_up(addr: u64);
        fn qb_bt_connect(
            addr: u64,
            vendor_uuids_16be: *const u8,
            vendor_count: usize,
            plain_spp_uuid_16be: *const u8,
            out_err: *mut *mut c_char,
        ) -> *mut c_void;
        fn qb_bt_read(handle: *mut c_void, buf: *mut u8, len: usize, timeout_ms: c_int, out_err: *mut *mut c_char) -> c_int;
        fn qb_bt_write(handle: *mut c_void, data: *const u8, len: usize, out_err: *mut *mut c_char) -> c_int;
        fn qb_bt_close(handle: *mut c_void);
        fn qb_bt_free_str(s: *mut c_char);
    }

    pub struct Link(*mut c_void);

    // SAFETY: `QBChannelHolder` synchronizes all reads/writes/closes via `NSCondition` and the dedicated IOBluetooth thread.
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
        /// Ok(0) on timeout (50 ms), Err when the link is gone.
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

    fn vendor_uuid_bytes() -> Vec<u8> {
        let mut bytes = Vec::with_capacity(SPP_UUIDS.len() * 16);
        for u in SPP_UUIDS { bytes.extend_from_slice(&u.to_be_bytes()); }
        bytes
    }

    pub fn paired() -> Vec<Device> {
        let uuids = vendor_uuid_bytes();
        let mut ptr: *mut QBBtDevice = std::ptr::null_mut();
        let count = unsafe { qb_bt_paired(uuids.as_ptr(), SPP_UUIDS.len(), &mut ptr) };
        if ptr.is_null() || count == 0 {
            if !ptr.is_null() { unsafe { qb_bt_free_paired(ptr, count); } }
            return Vec::new();
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, count) };
        let out = slice.iter().map(|d| Device {
            addr: d.addr,
            name: if d.name.is_null() { String::new() } else { unsafe { CStr::from_ptr(d.name) }.to_string_lossy().into_owned() },
            connected: d.connected,
            vendor: d.vendor,
        }).collect();
        unsafe { qb_bt_free_paired(ptr, count); }
        out
    }

    pub fn bring_up(addr: u64) {
        unsafe { qb_bt_bring_up(addr); }
    }

    pub fn connect(addr: u64) -> Result<Link, String> {
        let uuids = vendor_uuid_bytes();
        let plain = PLAIN_SPP.to_be_bytes();
        let mut err_ptr: *mut c_char = std::ptr::null_mut();
        let handle = unsafe { qb_bt_connect(addr, uuids.as_ptr(), SPP_UUIDS.len(), plain.as_ptr(), &mut err_ptr) };
        if handle.is_null() {
            Err(unsafe { take_err(err_ptr, "connect failed") })
        } else {
            Ok(Link(handle))
        }
    }
}
