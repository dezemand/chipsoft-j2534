# CHIPSOFT J2534 USB protocol

How the CHIPSOFT J2534 Lite, Mid and Pro adapters are driven over USB, as
the vendor's Windows J2534 driver (`j2534_interface.dll`, package v1.52)
does it. Worked out by reading that driver; the parts marked
**[hardware]** were confirmed on a J2534 Pro with firmware 1.5.1. The
driver DLL is byte-identical in the Lite, Mid and Pro packages: all three
models speak this protocol and differ in what their firmware accepts.

## Transport

- USB CDC-ACM (virtual serial port), VID `0x0483`, PID `0x5740`, product
  string `CHIPSOFT J2534 adapter` **[hardware]**. Every OS has the driver
  (`/dev/cu.usbmodem*` on macOS, `/dev/ttyACM*` on Linux, a COM port on
  Windows). The vendor driver finds the first device with these IDs.
- The vendor driver opens it at 115200 8N1 without flow control, DTR and RTS
  asserted, and purges both buffers. The baud rate does not matter.
- This is the adapter's **J2534 firmware**. The vendor's `binupdate.exe`
  can load K-Line or CANHacker firmware instead, which enumerate
  differently and speak other protocols.
- The adapter does not answer text (Tactrix OpenPort style) commands
  **[hardware]**. The vendor driver's `OpenPort2Mode` option only changes
  its own behaviour (see Writing).

## Framing [hardware]

Requests and replies share one 8-byte header, little-endian:

| Offset | Size | Field |
|---|---|---|
| 0 | u16 | command (the reply repeats it) |
| 2 | u16 | payload length |
| 4 | u16 | status: 0 in requests; in replies 0 = OK, else an error (see Status codes) |
| 6 | u16 | checksum: 16-bit sum of the payload bytes |
| 8 | len | payload |

One reply per request, one request at a time. The vendor driver writes
header and payload in one write, reads the 8-byte header, then the payload,
and allows 3 s per command (plus the message timeout for writes and the
wait for reads). It rejects a reply whose command differs, whose status is
non-zero (the payload is then ignored), whose checksum is wrong, or whose
length is not the command's (see the table).

## Commands

| Code | Name | Request | Reply |
|---|---|---|---|
| 0x01 | GET_INFO | – | ASCII, e.g. `CHIPSOFT J2534 Pro v. 1.5.1` **[hardware]** |
| 0x03 | GET_SN | – | 12 bytes **[hardware]** |
| 0x04 | CONNECT | u32 protocol, u32 flags, u32 baud | – **[hardware]** |
| 0x05 | DISCONNECT | u32 channel | – **[hardware]** |
| 0x06 | FAST_INIT | message (see Messages); +14 = 1 when a response is wanted | – or message |
| 0x07 | FIVE_BAUD_INIT | u32 channel, u8 address (5 bytes) | 2 or 3 bytes; the first two are the key bytes |
| 0x08 | OPEN_DEVICE | – | u32 adapter clock (ms), i32 model **[hardware]** |
| 0x0B | SET_PARAM | u32 channel, u32 parameter, u32 value | – **[hardware]** |
| 0x0C | GET_PARAM | u32 channel, u32 parameter, u32 0 | u32 value **[hardware]** |
| 0x0D | GET_VOLTAGE | – | u32 battery mV, OBD pin 16 **[hardware]** |
| 0x0E | SET_PROG_VOLTAGE | u32 pin, u32 mV (0xFFFFFFFE short to ground, 0xFFFFFFFF off) | – |
| 0x0F | WRITE_MSG | u32 timeout ms, message | 8 bytes, apparently u32 send time, u32 match code |
| 0x10 | READ_MSGS | u32 channel, u32 wait ms | u16 count, u16 unused, then `count` messages **[hardware: empty]** |
| 0x11 | CLEAR_TX | u32 channel | – **[hardware]** |
| 0x12 | CLEAR_RX | u32 channel | – **[hardware]** |
| 0x17 | ADD_FILTER | see Filters (71 bytes) | u32 filter ID **[hardware]** |
| 0x18 | CLEAR_FILTERS | u32 channel | – **[hardware]** |
| 0x19 | DEL_FILTER | u32 channel, u32 filter ID | – **[hardware]** |
| 0x1A | ADD_PERIODIC | see Periodic messages (25 bytes) | u16 ID |
| 0x1B | DEL_PERIODIC | u16 ID, 4 more bytes (see Periodic messages) | – |
| 0x1C | CLEAR_PERIODIC | u32 channel | – **[hardware]** |
| 0x20 | CLOSE_DEVICE | – | 8 bytes, same layout as OPEN_DEVICE **[hardware]** |
| 0x21 | GET_PROG_VOLTAGE | – | u32 mV **[hardware]** |
| 0x22 | WRITE_ASYNC | as WRITE_MSG | as WRITE_MSG |
| 0x23 | IOCTL | u32 channel, u32 IOCTL ID (0x8000 SW_CAN_HS, 0x8001 SW_CAN_NS) | – |

Codes the vendor driver names but never sends: 0x00 UPDATE, 0x02
GET_UNIQUE_SN, 0x09 REBOOT, 0x0A GO2_BOOT, 0x13–0x16 and 0x1D–0x1F (older
CAN and KWP commands), 0xF010–0xF014 (adapter locking, serial number and
firmware CRC). Do not send them: some reflash or lock the adapter.

## Session

Open: OPEN_DEVICE, then GET_INFO. The vendor driver refuses to work unless
the info string contains `1.5` (firmware 1.5.x), and then sends
CLOSE_DEVICE. OPEN_DEVICE returns the adapter clock in ms (it restarts near
0 on every open **[hardware]**) and the model:

| Model value | Model |
|---|---|
| 2 (or -1) | Lite |
| 3 | Mid |
| 4 | Pro **[hardware]** |

Close: CLOSE_DEVICE. The vendor driver does not disconnect channels first.

## Channels and protocols

The adapter's channel number is the J2534 protocol ID: every command takes
the protocol ID where J2534 has a channel, so each protocol can be open
once (the vendor driver hands applications its own channel counter
instead). CONNECT gets the J2534 protocol, flags and baud rate unchanged.
Before sending it, the vendor driver checks:

- the protocol is not already open (status 0x49);
- the model supports it (status 0x26):

| Protocol | ID | Lite | Mid | Pro |
|---|---|---|---|---|
| ISO9141 | 0x03 | ✓ | ✓ | ✓ |
| ISO14230 | 0x04 | ✓ | ✓ | ✓ |
| CAN | 0x05 | ✓ | ✓ | ✓ **[hardware]** |
| ISO15765 | 0x06 | ✓ | ✓ | ✓ |
| GM_UART_PS | 0x8009 | ✓ | ✓ | ✓ |
| RS485_ISO9141 (vendor) | 0x10000 | ✓ | ✓ | ✓ |
| RS485_ISO14230 (vendor) | 0x10001 | ✓ | ✓ | ✓ |
| CAN_PS | 0x8004 | | ✓ | ✓ **[hardware]** |
| ISO15765_PS | 0x8005 | | ✓ | ✓ |
| SW_ISO15765_PS | 0x8007 | | ✓ | ✓ |
| SW_CAN_PS | 0x8008 | | ✓ | ✓ |
| FT_CAN_PS | 0x800F | | ✓ | ✓ |
| FT_ISO15765_PS | 0x8010 | | ✓ | ✓ |
| ISO9141_PS | 0x8002 | | | ✓ |
| ISO14230_PS | 0x8003 | | | ✓ |

- the baud rate is in range (status 0x8F): K-line protocols 1–115200, CAN
  and ISO 15765 2400–1000000, single-wire CAN 2400–83333.

Connect flags are not checked by the driver; the firmware rejects bad ones
(0x4F, 0x50). Single-wire CAN needs vehicle voltage to connect (status 0xD4
on USB power **[hardware]**).

**J1962 pins.** Every channel has a pin list: K-line protocols {7, 15} ({7}
with ISO9141_K_LINE_ONLY), CAN, ISO 15765 and RS485 {6, 14}, `_PS`
protocols none until SET_PARAM J1962_PINS (0x8001, value `0x0000PPSS`).
Write, filters, clear TX/RX, periodic messages, fast and five-baud init and
IOCTL on a channel without pins fail with status 0x45. The vendor driver
also refuses the same pin twice (0xC7) and pins another channel uses
(0x86), though it checks after sending. Which pins each model accepts is
decided by the firmware; per the vendor, Mid adds CAN on 3/11, Pro adds CAN
on 12/13, 1/9, 3/8 and K-line on 3, 8, 9, 11, 12, 13, 15 **[hardware: CAN_PS
on 3/11 accepted]**.

DISCONNECT drops the channel; the vendor driver also discards its buffered
messages and sends nothing else (no filter or periodic cleanup).

## Configuration

SET_PARAM and GET_PARAM carry J2534 parameter IDs and values unchanged
(units are J2534's), one parameter per command **[hardware: P1_MAX,
DATA_RATE, T3_MAX]**. The vendor driver additionally tracks:

- LOOPBACK (0x03): whether to put TX echoes in the receive queue (see
  Writing);
- CAN_MIXED_FORMAT (0x8000): 0, 1 or 2, else 0xCC; 1 is refused while the
  matching CAN channel is open (0xCD); with 1 or 2, raw CAN frames are read
  on the ISO 15765 channel (CAN→ISO15765, CAN_PS→ISO15765_PS,
  SW_CAN_PS→SW_ISO15765_PS);
- J1962_PINS (0x8001): see above.

## Messages

A 16-byte header precedes every message, in every direction:

| Offset | Size | Field |
|---|---|---|
| 0 | u32 | protocol (channel) |
| 4 | u32 | timestamp, adapter ms (in requests the host's estimate of it) |
| 8 | u16 | data length |
| 10 | u32 | TxFlags in requests, RxStatus in received messages |
| 14 | u16 | FAST_INIT request: 1 = response wanted; received: error, 0 = OK |
| 16 | len | data |

Data is J2534's: for CAN and ISO 15765 the 4-byte CAN ID first; K-line
messages carry header and data without checksum.

**Writing.** WRITE_MSG = u32 timeout (ms) + message, one message per
command. Timeout 0 is allowed; the vendor driver instead sends WRITE_ASYNC
(same payload) and later a WRITE_MSG from a background thread. With
LOOPBACK on, after a successful write the vendor driver queues a copy with
RxStatus `(TxFlags & 0x100) | TX_MSG_TYPE` itself. With its OpenPort2Mode
option, on CAN with LOOPBACK off it queues a copy with RxStatus 0 (for
software written against the Tactrix OpenPort 2.0). ISO-TP segmentation
and flow control are done by the adapter; the driver sends ISO 15765
messages whole.

**Reading.** READ_MSGS = u32 channel, u32 wait (ms). The adapter answers
after the wait with status 0x0F when nothing arrived **[hardware]**, or
with u16 count, u16 unused and that many messages. A reply may hold
messages of other open channels: the vendor driver routes each by its
protocol field. A message with error 0x27 (invalid K-line frame) is
dropped; another non-zero error fails the read. It converts timestamps to
µs for J2534 (ms × 1000) and passes RxStatus through. It polls in slices
(option SplitReadTimeout), retrying on statuses that mean "empty": 0x0F,
0x1F, 0x25, 0x37, 0x40, 0x5F, 0x85, 0x9C, 0xCF.

## Fast init and five-baud init

FAST_INIT: protocols ISO9141, ISO14230, their `_PS` and RS485 variants
(else 0x51). The request is a message whose data is the StartCommunication
request; TxFlags 0; +14 = 1 when the application wants the response. The
reply is empty or a message with the ECU's response. No ECU answer is
status 0x56.

FIVE_BAUD_INIT: ISO9141, ISO14230 and their `_PS` variants. Reply: the two
key bytes (a third byte, if present, is ignored). No answer is status 0x57.

## Filters

ADD_FILTER, 71 bytes **[hardware]**:

| Offset | Size | Field |
|---|---|---|
| 0 | u32 | channel |
| 4 | u32 | type: 1 pass, 2 block, 3 flow control |
| 8 | 21 | mask block |
| 29 | 21 | pattern block |
| 50 | 21 | flow-control block (zeros when none) |

Each block: data[12], u8 length, u32 protocol, u32 TxFlags; all three carry
the mask message's protocol and TxFlags. J2534 devices pass no received
messages until a filter lets them through; mask 00 / pattern 00 (length 1)
passes everything. At most 64 filters (0x22). Unknown filter ID on delete:
0x5D **[hardware]**.

## Periodic messages

ADD_PERIODIC, 25 bytes: u32 channel, u8 length (1–12), data[12], u32
interval (5–65535 ms), u32 TxFlags. Reply: u16 ID. At most 5 (0x32).

DEL_PERIODIC: u16 ID, then 4 bytes the vendor driver leaves undefined;
`chipsoft-j2534` sends the channel there. With no periodic messages the
adapter answers 0x30 **[hardware]**; deleting a running one is untested.

## Voltages

GET_VOLTAGE: battery at OBD pin 16, mV (a few mV on USB power alone
**[hardware]**). GET_PROG_VOLTAGE: programming output, mV.
SET_PROG_VOLTAGE: pin and mV, unchecked by the driver; pin 0 (J2534 "AUX")
is replaced by the option RemapAUXToPIN, 12 on Mid and Pro as shipped.
Per the vendor: all models can put 5 V on pin 12; Mid and Pro 5–20 V on
pins 8, 9, 11, 12, 13. The firmware rejects the rest (0x38, 0x39, 0x87,
0x89).

## Status codes

A non-zero status is the adapter's error code; the vendor driver shares
its numbering with its own errors and maps them to J2534 return codes:

| Status | J2534 |
|---|---|
| 0x0F, 0x1F, 0x25, 0x37, 0x40, 0x5F, 0x85, 0x9C, 0xCF | ERR_BUFFER_EMPTY |
| 0x10, 0x21 | ERR_NOT_SUPPORTED |
| 0x1D, 0x55, 0xBE, 0xC8, 0xCE, 0xD0 | ERR_TIMEOUT |
| 0x22, 0x32 | ERR_EXCEEDED_LIMIT |
| 0x23 | ERR_NOT_UNIQUE |
| 0x41, 0x8F | ERR_INVALID_BAUDRATE |
| 0x45 | ERR_PIN_INVALID |
| 0x4F, 0x50 | ERR_INVALID_FLAGS |
| 0x51 | ERR_INVALID_PROTOCOL_ID |
| 0x54, 0x8B, 0x8C | ERR_DEVICE_NOT_CONNECTED |
| 0x8A | ERR_NULL_PARAMETER |
| 0x8D | ERR_INVALID_DEVICE_ID |
| 0x90 | ERR_INVALID_CHANNEL_ID |
| 0x91, 0x97–0x99, 0xA5–0xAA, 0xB2 | ERR_INVALID_MSG |
| 0x96 | ERR_INVALID_TIME_INTERVAL |
| 0xA1 | ERR_BUFFER_OVERFLOW |
| anything else | ERR_FAILED |

Notable ones: 0x11 K-line not found (no vehicle power), 0x26 protocol not
supported, 0x30 no periodic messages, 0x45 J1962 pins needed, 0x49
protocol already open, 0x56 / 0x57 no ECU answer to fast / five-baud init,
0x5D filter not found, 0x88 incompatible firmware, 0xBD data bus not
connected, 0xD4 single-wire CAN without vehicle voltage. `src/error.rs`
names more.

## Not yet confirmed on a vehicle

Fast init, five-baud init, writing, received messages (header fields,
RxStatus, whether the adapter itself sends TX indications), periodic
messages, ISO 15765, and the programming voltage.
