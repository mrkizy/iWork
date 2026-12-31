//! 项目标记和旧对话编号使用规范大写 ULID，时钟与随机数由调用方提供。
use core::fmt;
use core::str::FromStr;

use ulid::Ulid;

/// `IdGenerator` 端口产出的原始 128 位 ULID（高 48 位毫秒时间戳，低 80 位随机部分）。
///
/// 端口实现（daemon）要保证单调：同一毫秒内用 [`RawUlid::increment`] 递增随机部分，
/// 时钟回拨时沿用上一次的毫秒数继续递增。domain 自己不对单调性做任何假设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RawUlid(u128);

impl RawUlid {
    /// 由毫秒时间戳与随机部分拼出 ULID；时间戳超出 48 位、随机部分超出 80 位的高位被截掉。
    pub const fn from_parts(timestamp_ms: u64, random: u128) -> Self {
        Self(Ulid::from_parts(timestamp_ms, random).0)
    }

    pub const fn from_u128(value: u128) -> Self {
        Self(value)
    }

    pub const fn to_u128(self) -> u128 {
        self.0
    }

    pub const fn timestamp_ms(self) -> u64 {
        Ulid(self.0).timestamp_ms()
    }

    pub const fn random(self) -> u128 {
        Ulid(self.0).random()
    }

    /// 随机部分加一、时间戳不变；随机部分已到最大值时返回 `None`（调用方应等到下一毫秒）。
    pub const fn increment(self) -> Option<Self> {
        match Ulid(self.0).increment() {
            Ok(next) => Some(Self(next.0)),
            Err(_) => None,
        }
    }
}

/// 字符串解析成 ID 失败。`kind` 点名是哪种 ID，`input` 是原文，读日志的人能直接定位。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("无法解析 {kind} ID {input:?}：{reason}")]
pub struct IdParseError {
    pub kind: &'static str,
    pub input: String,
    pub reason: IdParseReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdParseReason {
    /// 长度不是 26
    InvalidLength,
    /// 含 Crockford base32 以外的字符
    InvalidChar,
    /// 能解码但不是规范写法（小写，或首字符超过 7 导致高位溢出）。
    /// 存储与查询按字符串比较 ID，非规范写法会让同一个 ID 有两种文本，所以拒收。
    NotCanonical,
}

impl fmt::Display for IdParseReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidLength => "长度必须是 26 个字符",
            Self::InvalidChar => "含 Crockford base32 以外的字符",
            Self::NotCanonical => "不是规范写法（须为大写，且首字符不超过 7）",
        })
    }
}

/// 解析 26 字符规范 ULID 文本，失败时带上 ID 种类与原文。
fn parse_ulid(kind: &'static str, input: &str) -> Result<Ulid, IdParseError> {
    let fail = |reason| IdParseError {
        kind,
        input: input.to_owned(),
        reason,
    };
    let ulid = Ulid::from_string(input).map_err(|e| {
        fail(match e {
            ulid::DecodeError::InvalidLength => IdParseReason::InvalidLength,
            ulid::DecodeError::InvalidChar => IdParseReason::InvalidChar,
        })
    })?;
    let mut buf = [0u8; ulid::ULID_LEN];
    if ulid.array_to_str(&mut buf) != input {
        return Err(fail(IdParseReason::NotCanonical));
    }
    Ok(ulid)
}

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident, $kind:literal) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Ulid);

        impl $name {
            /// ID 种类名，用于错误信息与日志。
            pub const KIND: &'static str = $kind;

            /// 把 `IdGenerator` 端口产出的原始值包成本类型。
            pub const fn from_raw(raw: RawUlid) -> Self {
                Self(Ulid(raw.0))
            }

            pub const fn to_raw(self) -> RawUlid {
                RawUlid(self.0 .0)
            }
        }

        /// 26 字符规范 ULID 文本（大写 Crockford base32）。
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(&self.0, f)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($name), "({})"), self.0)
            }
        }

        /// 只接受 26 字符规范写法；失败返回点名种类与原文的 [`IdParseError`]。
        impl FromStr for $name {
            type Err = IdParseError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                parse_ulid($kind, s).map(Self)
            }
        }
    };
}

define_id!(ProjectId, "project");
define_id!(ConversationId, "conversation");
