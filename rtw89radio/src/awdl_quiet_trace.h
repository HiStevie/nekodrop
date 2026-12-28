// SPDX-License-Identifier: GPL-2.0-only
// When a fast receive stops dead, records for a minute what still passes in
// each direction: kind, TCP flags, numbers and sizes, never any content.
#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <span>
#include <string>

namespace rtw89 {

// One line about an AWDL data frame, or empty when it is not one.
// Of an A-MSDU only the first packet is described.
inline std::string describe_awdl_data(std::span<const uint8_t> f) {
    if (f.size() < 24 || (f[0] & 0x0cu) != 0x08u || (f[0] & 0x40u)) return {};
    const bool qos = (f[0] & 0x80u) != 0;
    size_t at = qos ? 26 : 24;
    const bool amsdu = qos && f.size() > 24 && (f[24] & 0x80u);
    if (amsdu) at += 14;
    constexpr std::array<uint8_t, 8> llc{0xaa, 0xaa, 0x03, 0x00, 0x17, 0xf2, 0x08, 0x00};
    if (f.size() < at + 16) return {};
    for (size_t i = 0; i < llc.size(); ++i)
        if (f[at + i] != llc[i]) return {};
    at += 16; // LLC and the AWDL data header, whose last two bytes are the EtherType
    const auto be16 = [&](size_t i) { return unsigned(f[i]) << 8 | f[i + 1]; };
    const auto be32 = [&](size_t i) { return be16(i) << 16 | be16(i + 2); };
    std::string line = "seq " + std::to_string((f[22] | f[23] << 8) >> 4);
    if (f[1] & 0x08u) line += " retry";
    if (amsdu) line += " A-MSDU";
    if (be16(at - 2) != 0x86ddu || f.size() < at + 40) return line + ", not IPv6";
    const unsigned payload = be16(at + 4), next = f[at + 6];
    at += 40;
    if (next == 58 && f.size() > at) return line + ", ICMPv6 type " + std::to_string(f[at]);
    if (next == 17) return line + ", UDP " + std::to_string(payload) + " bytes";
    if (next != 6 || f.size() < at + 20) return line + ", next header " + std::to_string(next);
    const unsigned header = (f[at + 12] >> 4) * 4u, flags = f[at + 13];
    char tcp[160];
    std::snprintf(tcp, sizeof(tcp), ", TCP %u->%u%s%s%s%s seq %u ack %u window %u, %u bytes",
                  be16(at), be16(at + 2), flags & 2u ? " SYN" : "", flags & 1u ? " FIN" : "",
                  flags & 4u ? " RST" : "", flags & 16u ? " ACK" : "", be32(at + 4), be32(at + 8),
                  be16(at + 14), payload > header ? payload - header : 0);
    return line + tcp;
}

class QuietTrace {
public:
    static constexpr uint64_t kSlotUs = 1000000;
    static constexpr uint64_t kTraceUs = 60000000;
    static constexpr unsigned kFast = 200; // frames in one second: a file is arriving
    static constexpr unsigned kSlow = 5;
    static constexpr unsigned kMaxLines = 60; // in each direction

    void on_data(uint64_t now_us) {
        tick(now_us);
        ++count_;
    }

    // True once, when a second of fast receive was followed by two quiet ones.
    bool tick(uint64_t now_us) {
        if (!slot_start_) slot_start_ = now_us;
        while (now_us - slot_start_ >= kSlotUs) {
            if (count_ >= kFast) {
                fast_ = true;
                quiet_ = 0;
                until_ = 0;
            } else if (fast_ && count_ <= kSlow) {
                if (++quiet_ == 2) {
                    fast_ = false;
                    until_ = now_us + kTraceUs;
                    rx_lines_ = tx_lines_ = 0;
                    started_ = true;
                }
            } else {
                quiet_ = 0;
            }
            count_ = 0;
            slot_start_ += kSlotUs;
            // Long idle: nothing more to learn from empty seconds.
            if (!fast_ && now_us - slot_start_ >= 4 * kSlotUs) slot_start_ = now_us;
        }
        return started_;
    }
    bool take_started() {
        const bool started = started_;
        started_ = false;
        return started;
    }
    bool want(uint64_t now_us, bool transmit) {
        if (!until_ || now_us >= until_) return false;
        auto& lines = transmit ? tx_lines_ : rx_lines_;
        return lines < kMaxLines && ++lines;
    }
    void clear() { *this = {}; }

private:
    uint64_t slot_start_ = 0, until_ = 0;
    unsigned count_ = 0, quiet_ = 0, rx_lines_ = 0, tx_lines_ = 0;
    bool fast_ = false, started_ = false;
};

} // namespace rtw89
