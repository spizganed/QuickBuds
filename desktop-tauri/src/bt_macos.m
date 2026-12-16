#import <Foundation/Foundation.h>
#import <IOBluetooth/IOBluetooth.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// One paired device: its service class UUIDs come from the system's cached SDP records, 16 bytes each, big-endian.
// The Rust side picks the brand from them (`Brand::detect`).
typedef struct {
    uint64_t addr;
    char *name;
    bool connected;
    uint8_t *uuids;
    size_t uuid_count;
} QBBtDevice;

static NSThread *s_bt_thread = nil;
static CFRunLoopRef s_bt_runloop = NULL;
static dispatch_semaphore_t s_bt_ready = nil;

@interface QBBtThreadRunner : NSObject
@end

@implementation QBBtThreadRunner
- (void)threadMain:(id)unused {
    (void)unused;
    @autoreleasepool {
        NSRunLoop *rl = [NSRunLoop currentRunLoop];
        // Keep the run loop alive indefinitely.
        [rl addPort:[NSMachPort port] forMode:NSDefaultRunLoopMode];
        s_bt_runloop = [rl getCFRunLoop];
        CFRetain(s_bt_runloop);
        dispatch_semaphore_signal(s_bt_ready);
        while (true) {
            @autoreleasepool {
                [rl runMode:NSDefaultRunLoopMode beforeDate:[NSDate distantFuture]];
            }
        }
    }
}
@end

static void ensure_bt_thread(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        s_bt_ready = dispatch_semaphore_create(0);
        QBBtThreadRunner *runner = [[QBBtThreadRunner alloc] init];
        s_bt_thread = [[NSThread alloc] initWithTarget:runner selector:@selector(threadMain:) object:nil];
        [s_bt_thread setName:@"QuickBuds.IOBluetooth"];
        [s_bt_thread start];
        dispatch_semaphore_wait(s_bt_ready, DISPATCH_TIME_FOREVER);
    });
}

static void bt_sync(void (^block)(void)) {
    ensure_bt_thread();
    if ([NSThread currentThread] == s_bt_thread) {
        @autoreleasepool {
            @try {
                block();
            } @catch (NSException *ex) {
                NSLog(@"QuickBuds IOBluetooth exception: %@", ex);
            }
        }
        return;
    }
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    CFRunLoopPerformBlock(s_bt_runloop, kCFRunLoopCommonModes, ^{
        @autoreleasepool {
            @try {
                block();
            } @catch (NSException *ex) {
                NSLog(@"QuickBuds IOBluetooth exception: %@", ex);
            }
        }
        dispatch_semaphore_signal(done);
    });
    CFRunLoopWakeUp(s_bt_runloop);
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    dispatch_release(done);
}

static void addr_to_bt(uint64_t addr, BluetoothDeviceAddress *out) {
    for (int i = 0; i < 6; i++) {
        out->data[i] = (uint8_t)((addr >> ((5 - i) * 8)) & 0xFF);
    }
}

static uint64_t bt_to_addr(const BluetoothDeviceAddress *a) {
    if (!a) return 0;
    uint64_t v = 0;
    for (int i = 0; i < 6; i++) {
        v = (v << 8) | (uint64_t)a->data[i];
    }
    return v;
}

static NSArray<IOBluetoothSDPUUID *> *make_uuids(const uint8_t *uuids_16be, size_t count) {
    NSMutableArray<IOBluetoothSDPUUID *> *arr = [NSMutableArray arrayWithCapacity:count];
    for (size_t i = 0; i < count; i++) {
        IOBluetoothSDPUUID *u = [IOBluetoothSDPUUID uuidWithBytes:uuids_16be + (i * 16) length:16];
        if (u) [arr addObject:u];
    }
    return arr;
}

static char *dup_cstr(NSString *s) {
    const char *utf8 = s ? [s UTF8String] : "";
    return strdup(utf8 ? utf8 : "");
}

/// The service class UUIDs of every cached SDP record of [dev], 16 bytes each, as malloc'd memory in [out].
static size_t copy_service_uuids(IOBluetoothDevice *dev, uint8_t **out) {
    NSMutableData *d = [NSMutableData data];
    @try {
        for (IOBluetoothSDPServiceRecord *rec in [dev services]) {
            IOBluetoothSDPDataElement *list = [rec getAttributeDataElement:kBluetoothSDPAttributeIdentifierServiceClassIDList];
            for (IOBluetoothSDPDataElement *e in [list getArrayValue]) {
                IOBluetoothSDPUUID *u = [[e getUUIDValue] getUUIDWithLength:16];
                if (u && [u length] == 16) [d appendBytes:[u bytes] length:16];
            }
        }
    } @catch (NSException *exception) {
        NSLog(@"QuickBuds: SDP record parsing failed: %@: %@", exception.name, exception.reason);
    }
    *out = NULL;
    if (d.length == 0) return 0;
    *out = (uint8_t *)malloc(d.length);
    if (!*out) return 0;
    memcpy(*out, d.bytes, d.length);
    return d.length / 16;
}

@interface QBSDPHelper : NSObject <IOBluetoothDeviceAsyncCallbacks> {
@public
    NSCondition *cond;
    BOOL done;
    IOReturn status;
    BOOL callbackRetained;
}
- (void)retainForCallback;
- (void)releaseCallbackRetain;
@end

@implementation QBSDPHelper
- (instancetype)init {
    if ((self = [super init])) {
        cond = [[NSCondition alloc] init];
        done = NO;
        status = kIOReturnError;
        callbackRetained = NO;
    }
    return self;
}
- (void)dealloc {
    [cond release];
    [super dealloc];
}
- (void)retainForCallback {
    [cond lock];
    if (!callbackRetained) {
        callbackRetained = YES;
        [self retain];
    }
    [cond unlock];
}
- (void)releaseCallbackRetain {
    [cond lock];
    BOOL release = callbackRetained;
    callbackRetained = NO;
    [cond unlock];
    if (release) [self release];
}
- (void)remoteNameRequestComplete:(IOBluetoothDevice *)device status:(IOReturn)s {
    (void)device; (void)s;
}
- (void)connectionComplete:(IOBluetoothDevice *)device status:(IOReturn)s {
    (void)device; (void)s;
}
// IOBluetooth does not retain the target of performSDPQuery:. The caller gives the query one extra
// reference (start_sdp_query), and this callback releases it, so a late callback never hits a freed helper.
- (void)sdpQueryComplete:(IOBluetoothDevice *)device status:(IOReturn)s {
    (void)device;
    [cond lock];
    status = s;
    done = YES;
    [cond broadcast];
    [cond unlock];
    [self release];
}
@end

/// Starts an SDP query on the bt thread. On success the query owns one reference to [sdp] until its callback.
static IOReturn start_sdp_query(IOBluetoothDevice *dev, QBSDPHelper *sdp, NSArray *uuids) {
    __block IOReturn ret = kIOReturnSuccess;
    bt_sync(^{
        [sdp retain];
        ret = uuids ? [dev performSDPQuery:sdp uuids:uuids] : [dev performSDPQuery:sdp];
        // On an error no callback comes, so give the reference back here.
        if (ret != kIOReturnSuccess) [sdp release];
    });
    return ret;
}

@interface QBChannelHolder : NSObject <IOBluetoothRFCOMMChannelDelegate> {
@public
    NSCondition *cond;
    NSMutableData *rxBuf;
    IOBluetoothRFCOMMChannel *channel;
    UInt16 mtu;
    BOOL openDone;
    IOReturn openStatus;
    BOOL closed;
    BOOL closing;
    BOOL writeDone;
    IOReturn writeStatus;
    // The chunk the writer waits for (its refcon).
    void *writeRefcon;
    // Chunks that writeAsync may still read. Touched only on the bt thread.
    NSMutableArray<NSData *> *pendingWrites;
    // The open channel owns one reference ([drop_channel_ref]).
    BOOL channelRef;
}
@end

/// Drops the channel's reference to its delegate. IOBluetooth does not retain the delegate and still calls it
/// after setDelegate:nil (Apple FB13705522, see Chromium's bluetooth_rfcomm_channel_mac.mm), so the holder lives
/// until the channel's last callback, and goes one run-loop turn after it. Runs on the bt thread only.
static void drop_channel_ref(QBChannelHolder *h) {
    if (!h->channelRef) return;
    h->channelRef = NO;
    [h->channel setDelegate:nil];
    [h release];
}

@implementation QBChannelHolder
- (instancetype)init {
    if ((self = [super init])) {
        cond = [[NSCondition alloc] init];
        rxBuf = [[NSMutableData alloc] init];
        channel = nil;
        mtu = 0;
        openDone = NO;
        openStatus = kIOReturnError;
        closed = NO;
        closing = NO;
        writeDone = NO;
        writeStatus = kIOReturnSuccess;
        writeRefcon = NULL;
        pendingWrites = [[NSMutableArray alloc] init];
        channelRef = NO;
    }
    return self;
}
// The last reference goes on the bt thread, after the channel's last callback.
- (void)dealloc {
    [channel setDelegate:nil];
    [channel release];
    [pendingWrites release];
    [rxBuf release];
    [cond release];
    [super dealloc];
}
- (void)rfcommChannelOpenComplete:(IOBluetoothRFCOMMChannel *)rfcommChannel status:(IOReturn)error {
    [cond lock];
    openStatus = error;
    openDone = YES;
    BOOL wasClosing = closing;
    [cond broadcast];
    [cond unlock];
    // A failed open sends no rfcommChannelClosed. A callback already queued behind this one still runs first:
    // the block keeps self alive until the next run-loop turn.
    if (error != kIOReturnSuccess) {
        CFRunLoopPerformBlock(s_bt_runloop, kCFRunLoopCommonModes, ^{ drop_channel_ref(self); });
        CFRunLoopWakeUp(s_bt_runloop);
    } else if (wasClosing) {
        // The caller timed out and ran shutdown_holder before the open completed; close the late-opened
        // channel so rfcommChannelClosed fires and drops the holder reference.
        [rfcommChannel closeChannel];
    }
}
- (void)rfcommChannelData:(IOBluetoothRFCOMMChannel *)rfcommChannel data:(void *)dataPointer length:(size_t)dataLength {
    (void)rfcommChannel;
    [cond lock];
    if (!closing && dataPointer && dataLength > 0) {
        [rxBuf appendBytes:dataPointer length:dataLength];
        [cond broadcast];
    }
    [cond unlock];
}
- (void)rfcommChannelClosed:(IOBluetoothRFCOMMChannel *)rfcommChannel {
    (void)rfcommChannel;
    [cond lock];
    closed = YES;
    [cond broadcast];
    [cond unlock];
    // The channel's last callback. The last holder reference can go with it, and dealloc releases the channel:
    // dropped here, that could free the channel inside its own callback (D1 #330). The block keeps self alive
    // until the next run-loop turn, outside the callback.
    CFRunLoopPerformBlock(s_bt_runloop, kCFRunLoopCommonModes, ^{ drop_channel_ref(self); });
    CFRunLoopWakeUp(s_bt_runloop);
}
// Runs on the bt thread. [refcon] is the NSData of the chunk, which writeAsync no longer reads.
- (void)rfcommChannelWriteComplete:(IOBluetoothRFCOMMChannel *)rfcommChannel refcon:(void *)refcon status:(IOReturn)error {
    (void)rfcommChannel;
    [cond lock];
    // A late callback of a timed-out chunk does not complete the current chunk.
    if (refcon == writeRefcon) {
        writeStatus = error;
        writeDone = YES;
        [cond broadcast];
    }
    [cond unlock];
    [pendingWrites removeObjectIdenticalTo:(NSData *)refcon];
}
@end

/// Closes the channel and drops the caller's reference to [holder]. Call it only inside bt_sync. The channel
/// keeps its own reference until its last callback ([drop_channel_ref]); the channel and the chunks that
/// writeAsync may still read go with the holder.
static void shutdown_holder(QBChannelHolder *holder) {
    [holder->cond lock];
    holder->closing = YES;
    holder->closed = YES;
    [holder->cond broadcast];
    [holder->cond unlock];
    [holder->channel closeChannel];
    [holder release];
}

size_t qb_bt_paired(QBBtDevice **out_devices) {
    __block QBBtDevice *arr = NULL;
    __block size_t count = 0;
    bt_sync(^{
        NSArray *paired = [IOBluetoothDevice pairedDevices];
        if (!paired || paired.count == 0) return;
        arr = (QBBtDevice *)calloc(paired.count, sizeof(QBBtDevice));
        if (!arr) return;
        for (IOBluetoothDevice *dev in paired) {
            const BluetoothDeviceAddress *baddr = [dev getAddress];
            if (!baddr) continue;
            NSString *name = [dev name];
            if (!name || name.length == 0) name = [dev nameOrAddress];
            arr[count].addr = bt_to_addr(baddr);
            arr[count].name = dup_cstr(name);
            arr[count].connected = [dev isConnected] ? true : false;
            arr[count].uuid_count = copy_service_uuids(dev, &arr[count].uuids);
            count++;
        }
    });
    *out_devices = arr;
    return count;
}

void qb_bt_free_paired(QBBtDevice *devices, size_t count) {
    if (!devices) return;
    for (size_t i = 0; i < count; i++) {
        free(devices[i].name);
        free(devices[i].uuids);
    }
    free(devices);
}

void qb_bt_free_bytes(uint8_t *p) { free(p); }

/// A fresh SDP query of a connected device, then its service class UUIDs ([copy_service_uuids]). On a failed
/// or slow query the cached records answer.
size_t qb_bt_services(uint64_t addr, uint8_t **out) {
  @autoreleasepool {
    __block IOBluetoothDevice *dev = nil;
    bt_sync(^{
        BluetoothDeviceAddress baddr;
        addr_to_bt(addr, &baddr);
        dev = [[IOBluetoothDevice deviceWithAddress:&baddr] retain];
    });
    *out = NULL;
    if (!dev) return 0;
    QBSDPHelper *sdp = [[QBSDPHelper alloc] init];
    IOReturn q_ret = start_sdp_query(dev, sdp, nil);
    if (q_ret == kIOReturnSuccess) {
        [sdp->cond lock];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:6.0];
        while (!sdp->done) {
            if (![sdp->cond waitUntilDate:deadline]) break;
        }
        [sdp->cond unlock];
    }
    [sdp release];
    __block size_t n = 0;
    bt_sync(^{
        n = copy_service_uuids(dev, out);
        [dev release];
    });
    return n;
  }
}

void qb_bt_bring_up(uint64_t addr) {
    bt_sync(^{
        BluetoothDeviceAddress baddr;
        addr_to_bt(addr, &baddr);
        IOBluetoothDevice *dev = [IOBluetoothDevice deviceWithAddress:&baddr];
        if (dev && ![dev isConnected]) {
            [dev openConnection:nil];
        }
    });
}

static QBChannelHolder *open_channel(IOBluetoothDevice *dev, BluetoothRFCOMMChannelID ch_id, char **out_err) {
  @autoreleasepool {
    QBChannelHolder *holder = [[QBChannelHolder alloc] init];
    __block IOReturn sync_err = kIOReturnSuccess;
    __block IOBluetoothRFCOMMChannel *chan = nil;
    bt_sync(^{
        sync_err = [dev openRFCOMMChannelAsync:&chan withChannelID:ch_id delegate:holder];
        if (sync_err == kIOReturnSuccess && chan) {
            // Retain explicitly so IOBluetooth/CoreBluetooth teardown cannot over-release the channel.
            // The holder owns it (released in dealloc), and the channel owns a holder reference until its last callback.
            [holder->cond lock];
            holder->channel = [chan retain];
            holder->channelRef = YES;
            [holder retain];
            if ([chan isOpen]) {
                holder->openStatus = kIOReturnSuccess;
                holder->openDone = YES;
            }
            [holder->cond unlock];
        }
    });
    if (sync_err != kIOReturnSuccess || !chan) {
        if (out_err) {
            NSString *msg = [NSString stringWithFormat:@"openRFCOMMChannelAsync channel %u: 0x%08x", ch_id, sync_err];
            *out_err = dup_cstr(msg);
        }
        bt_sync(^{ shutdown_holder(holder); });
        return nil;
    }
    [holder->cond lock];
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:8.0];
    while (!holder->openDone && !holder->closed) {
        if (![holder->cond waitUntilDate:deadline]) break;
    }
    BOOL opened = holder->openDone && holder->openStatus == kIOReturnSuccess && !holder->closed;
    IOReturn st = holder->openStatus;
    BOOL timed_out = !holder->openDone && !holder->closed;
    [holder->cond unlock];

    if (!opened) {
        if (out_err) {
            NSString *msg = timed_out
                ? [NSString stringWithFormat:@"open RFCOMM channel %u: timed out", ch_id]
                : [NSString stringWithFormat:@"open RFCOMM channel %u: 0x%08x", ch_id, st];
            *out_err = dup_cstr(msg);
        }
        bt_sync(^{ shutdown_holder(holder); });
        return nil;
    }
    __block UInt16 mtu = 0;
    bt_sync(^{
        [holder->cond lock];
        BOOL closed = holder->closed;
        IOBluetoothRFCOMMChannel *channel = holder->channel;
        [holder->cond unlock];
        if (!closed && channel) mtu = [channel getMTU];
    });
    holder->mtu = mtu ? mtu : 128;
    return holder;
  }
}

/// A link on the first of [uuids] (16 bytes each, in order) that the device offers and that opens. [fallback_16be]
/// (may be NULL) is tried only when the device offers none of [uuids].
void *qb_bt_connect(
    uint64_t addr,
    const uint8_t *vendor_uuids_16be,
    size_t vendor_count,
    const uint8_t *plain_spp_uuid_16be,
    char **out_err
) {
  @autoreleasepool {
    __block IOBluetoothDevice *dev = nil;
    __block BOOL is_connected = NO;
    __block BOOL needs_sdp = NO;
    __block NSArray<IOBluetoothSDPUUID *> *vendor_uuids = nil;
    __block IOBluetoothSDPUUID *plain_uuid = nil;

    bt_sync(^{
        BluetoothDeviceAddress baddr;
        addr_to_bt(addr, &baddr);
        dev = [[IOBluetoothDevice deviceWithAddress:&baddr] retain];
        if (!dev) return;
        is_connected = [dev isConnected];
        vendor_uuids = [make_uuids(vendor_uuids_16be, vendor_count) retain];
        plain_uuid = plain_spp_uuid_16be ? [[IOBluetoothSDPUUID uuidWithBytes:plain_spp_uuid_16be length:16] retain] : nil;
        BOOL have_vendor = NO;
        for (IOBluetoothSDPUUID *u in vendor_uuids) {
            if ([dev getServiceRecordForUUID:u]) {
                have_vendor = YES;
                break;
            }
        }
        needs_sdp = !have_vendor;
    });

    if (!dev) {
        if (out_err) *out_err = strdup("device not found");
        return NULL;
    }
    if (!is_connected) {
        bt_sync(^{
            [dev release];
            [vendor_uuids release];
            [plain_uuid release];
        });
        if (out_err) *out_err = strdup("device is not connected");
        return NULL;
    }

    BOOL offered = NO;
    NSString *last_err = @"no RFCOMM service found";

    if (needs_sdp) {
        QBSDPHelper *sdp = [[QBSDPHelper alloc] init];
        [sdp retainForCallback];
        NSMutableArray *all_uuids = [NSMutableArray arrayWithArray:vendor_uuids];
        if (plain_uuid) [all_uuids addObject:plain_uuid];
        IOReturn q_ret = start_sdp_query(dev, sdp, all_uuids);
        if (q_ret != kIOReturnSuccess) {
            [sdp releaseCallbackRetain];
            offered = YES;
            last_err = [NSString stringWithFormat:@"performSDPQuery: 0x%08x", q_ret];
        } else {
            [sdp->cond lock];
            NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:6.0];
            while (!sdp->done) {
                if (![sdp->cond waitUntilDate:deadline]) break;
            }
            BOOL ok = sdp->done && sdp->status == kIOReturnSuccess;
            IOReturn st = sdp->status;
            BOOL timed_out = !sdp->done;
            [sdp->cond unlock];
            if (!ok) {
                offered = YES;
                last_err = timed_out
                    ? @"SDP query timed out"
                    : [NSString stringWithFormat:@"SDP query failed: 0x%08x", st];
            }
        }
        [sdp release];
    }

    for (NSUInteger i = 0; i < vendor_uuids.count; i++) {
        IOBluetoothSDPUUID *u = vendor_uuids[i];
        __block BOOL found = NO;
        __block BluetoothRFCOMMChannelID ch = 0;
        bt_sync(^{
            IOBluetoothSDPServiceRecord *rec = [dev getServiceRecordForUUID:u];
            if (rec && [rec getRFCOMMChannelID:&ch] == kIOReturnSuccess) {
                found = YES;
            }
        });
        if (found) {
            offered = YES;
            char *ch_err = NULL;
            QBChannelHolder *holder = open_channel(dev, ch, &ch_err);
            if (holder) {
                bt_sync(^{
                    [dev release];
                    [vendor_uuids release];
                    [plain_uuid release];
                });
                return (void *)holder;
            }
            if (ch_err) {
                last_err = [NSString stringWithUTF8String:ch_err];
                free(ch_err);
            }
        }
    }

    if (!offered && plain_uuid) {
        __block BOOL found = NO;
        __block BluetoothRFCOMMChannelID ch = 0;
        bt_sync(^{
            IOBluetoothSDPServiceRecord *rec = [dev getServiceRecordForUUID:plain_uuid];
            if (!rec) rec = [dev getServiceRecordForUUID:[IOBluetoothSDPUUID uuid16:0x1101]];
            if (rec && [rec getRFCOMMChannelID:&ch] == kIOReturnSuccess) {
                found = YES;
            }
        });
        if (found) {
            char *ch_err = NULL;
            QBChannelHolder *holder = open_channel(dev, ch, &ch_err);
            if (holder) {
                bt_sync(^{
                    [dev release];
                    [vendor_uuids release];
                    [plain_uuid release];
                });
                return (void *)holder;
            }
            if (ch_err) {
                last_err = [NSString stringWithUTF8String:ch_err];
                free(ch_err);
            }
        } else {
            last_err = [NSString stringWithFormat:@"%@, no plain SPP service", last_err];
        }
    }

    if (out_err) *out_err = dup_cstr(last_err);
    bt_sync(^{
        [dev release];
        [vendor_uuids release];
        [plain_uuid release];
    });
    return NULL;
  }
}

int qb_bt_read(void *handle, uint8_t *buf, size_t len, int timeout_ms, char **out_err) {
    if (!handle) {
        if (out_err) *out_err = strdup("null handle");
        return -1;
    }
    QBChannelHolder *holder = (QBChannelHolder *)handle;
  @autoreleasepool {
    [holder->cond lock];
    if (holder->rxBuf.length == 0 && !holder->closed) {
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:((double)timeout_ms) / 1000.0];
        while (holder->rxBuf.length == 0 && !holder->closed) {
            if (![holder->cond waitUntilDate:deadline]) break;
        }
    }
    if (holder->rxBuf.length > 0) {
        size_t n = holder->rxBuf.length < len ? holder->rxBuf.length : len;
        memcpy(buf, holder->rxBuf.bytes, n);
        [holder->rxBuf replaceBytesInRange:NSMakeRange(0, n) withBytes:NULL length:0];
        [holder->cond unlock];
        return (int)n;
    }
    if (holder->closed) {
        [holder->cond unlock];
        if (out_err) *out_err = strdup("closed by the buds");
        return -1;
    }
    [holder->cond unlock];
    return 0;
  }
}

int qb_bt_write(void *handle, const uint8_t *data, size_t len, char **out_err) {
    if (!handle) {
        if (out_err) *out_err = strdup("null handle");
        return -1;
    }
    QBChannelHolder *holder = (QBChannelHolder *)handle;
  @autoreleasepool {
    __block UInt16 mtu = 0;
    bt_sync(^{
        if (holder->channel) mtu = [holder->channel getMTU];
    });
    if (mtu == 0) mtu = 128;

    size_t offset = 0;
    while (offset < len) {
        size_t remain = len - offset;
        UInt16 chunk = remain > (size_t)mtu ? mtu : (UInt16)remain;
        [holder->cond lock];
        if (holder->closed) {
            [holder->cond unlock];
            if (out_err) *out_err = strdup("closed by the buds");
            return -1;
        }
        // Rust frees [data] when this call returns, also on a timeout, so writeAsync gets a copy.
        // The holder keeps it until rfcommChannelWriteComplete or close.
        NSData *copy = [NSData dataWithBytes:data + offset length:chunk];
        holder->writeDone = NO;
        holder->writeStatus = kIOReturnSuccess;
        holder->writeRefcon = (void *)copy;
        [holder->cond unlock];

        __block IOReturn sync_ret = kIOReturnSuccess;
        bt_sync(^{
            if (!holder->channel || holder->closing) {
                sync_ret = kIOReturnNotOpen;
                return;
            }
            [holder->pendingWrites addObject:copy];
            sync_ret = [holder->channel writeAsync:(void *)copy.bytes length:chunk refcon:(void *)copy];
            // On an error none of the data was sent and no callback comes.
            if (sync_ret != kIOReturnSuccess) [holder->pendingWrites removeObjectIdenticalTo:copy];
        });
        if (sync_ret != kIOReturnSuccess) {
            if (out_err) {
                NSString *msg = [NSString stringWithFormat:@"writeAsync: 0x%08x", sync_ret];
                *out_err = dup_cstr(msg);
            }
            return -1;
        }

        [holder->cond lock];
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:5.0];
        while (!holder->writeDone && !holder->closed) {
            if (![holder->cond waitUntilDate:deadline]) break;
        }
        BOOL ok = holder->writeDone && holder->writeStatus == kIOReturnSuccess && !holder->closed;
        IOReturn st = holder->writeStatus;
        BOOL closed_after_write = holder->closed;
        BOOL timed_out = !holder->writeDone && !holder->closed;
        [holder->cond unlock];
        if (!ok) {
            if (out_err) {
                NSString *msg = closed_after_write ? @"closed by the buds"
                    : timed_out ? @"write timed out"
                    : [NSString stringWithFormat:@"write failed: 0x%08x", st];
                *out_err = dup_cstr(msg);
            }
            return -1;
        }
        offset += chunk;
    }
    return 0;
  }
}

void qb_bt_close(void *handle) {
    if (!handle) return;
    QBChannelHolder *holder = (QBChannelHolder *)handle;
    // The Rust handle's reference is dropped on the bt thread too.
    bt_sync(^{ shutdown_holder(holder); });
}

void qb_bt_free_str(char *s) {
    free(s);
}
