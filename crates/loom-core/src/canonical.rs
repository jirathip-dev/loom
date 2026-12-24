use std::fmt;

use serde::ser::{self, Serialize};

/// Why a value has no canonical bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalError {
    Unsized,
    Custom(String),
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsized => {
                f.write_str("a sequence or map of unknown length has no canonical form")
            }
            Self::Custom(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for CanonicalError {}

impl ser::Error for CanonicalError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self::Custom(message.to_string())
    }
}

/// Appends the canonical bytes of `value` to `out`; fails on a sequence or map of unknown length.
pub fn canonical<T: Serialize + ?Sized>(
    value: &T,
    out: &mut Vec<u8>,
) -> Result<(), CanonicalError> {
    stream(value, &mut |bytes| out.extend_from_slice(bytes))
}

pub(crate) fn stream<T: Serialize + ?Sized>(value: &T, sink: &mut dyn FnMut(&[u8])) -> Done {
    value.serialize(&mut Writer(sink))
}

struct Writer<'a>(&'a mut dyn FnMut(&[u8]));

type Done = Result<(), CanonicalError>;

macro_rules! numbers {
    ($($method:ident($number:ty))*) => {$(
        fn $method(self, v: $number) -> Done {
            (self.0)(&v.to_le_bytes());
            Ok(())
        }
    )*};
}

macro_rules! variants {
    ($($method:ident)*) => {$(
        fn $method(
            self,
            _name: &'static str,
            _index: u32,
            variant: &'static str,
            _len: usize,
        ) -> Result<Self, CanonicalError> {
            self.serialize_str(variant)?;
            Ok(self)
        }
    )*};
}

macro_rules! compounds {
    ($($compound:ident { $($method:ident($($key:ident)?))+ })*) => {$(
        impl ser::$compound for &mut Writer<'_> {
            type Ok = ();
            type Error = CanonicalError;
            $(fn $method<T: Serialize + ?Sized>(
                &mut self,
                $($key: &'static str,)?
                value: &T,
            ) -> Done {
                value.serialize(&mut **self)
            })+
            fn end(self) -> Done {
                Ok(())
            }
        }
    )*};
}

impl ser::Serializer for &mut Writer<'_> {
    type Ok = ();
    type Error = CanonicalError;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    numbers! {
        serialize_i8(i8) serialize_i16(i16) serialize_i32(i32) serialize_i64(i64)
        serialize_i128(i128) serialize_u8(u8) serialize_u16(u16) serialize_u32(u32)
        serialize_u64(u64) serialize_u128(u128) serialize_f32(f32) serialize_f64(f64)
    }
    variants! { serialize_tuple_variant serialize_struct_variant }

    fn serialize_bool(self, v: bool) -> Done {
        self.serialize_u8(v.into())
    }
    fn serialize_char(self, v: char) -> Done {
        self.serialize_u32(v.into())
    }
    fn serialize_str(self, v: &str) -> Done {
        self.serialize_bytes(v.as_bytes())
    }
    fn serialize_bytes(self, v: &[u8]) -> Done {
        self.serialize_seq(Some(v.len()))?;
        (self.0)(v);
        Ok(())
    }
    fn serialize_none(self) -> Done {
        self.serialize_u8(0)
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Done {
        self.serialize_u8(1)?;
        value.serialize(self)
    }
    fn serialize_unit(self) -> Done {
        Ok(())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Done {
        Ok(())
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
    ) -> Done {
        self.serialize_str(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Done {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        variant: &'static str,
        value: &T,
    ) -> Done {
        self.serialize_str(variant)?;
        value.serialize(self)
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self, CanonicalError> {
        let len = len.and_then(|len| u64::try_from(len).ok());
        self.serialize_u64(len.ok_or(CanonicalError::Unsized)?)?;
        Ok(self)
    }
    fn serialize_map(self, len: Option<usize>) -> Result<Self, CanonicalError> {
        self.serialize_seq(len)
    }
    fn serialize_tuple(self, _len: usize) -> Result<Self, CanonicalError> {
        Ok(self)
    }
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self, CanonicalError> {
        Ok(self)
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Self, CanonicalError> {
        Ok(self)
    }
}

compounds! {
    SerializeSeq { serialize_element() }
    SerializeTuple { serialize_element() }
    SerializeTupleStruct { serialize_field() }
    SerializeTupleVariant { serialize_field() }
    SerializeMap { serialize_key() serialize_value() }
    SerializeStruct { serialize_field(_key) }
    SerializeStructVariant { serialize_field(_key) }
}
