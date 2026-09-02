use crate::deserializer::NbtReadHelper;
use crate::serializer::WriteAdaptor;
use crate::tag::Nbt;
use crate::{END_ID, Error, get_nbt_string};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct NbtCompound(pub BTreeMap<String, Nbt>);

impl NbtCompound {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn insert(&mut self, name: String, value: impl Into<Nbt>) {
        self.0.insert(name, value.into());
    }

    pub fn put(mut self, name: impl Into<String>, value: impl Into<Nbt>) -> Self {
        self.insert(name.into(), value);
        self
    }

    pub fn put_mut(&mut self, name: impl Into<String>, value: impl Into<Nbt>) -> &mut Self {
        self.insert(name.into(), value);
        self
    }

    pub fn remove(&mut self, name: &str) -> Option<Nbt> {
        self.0.remove(name)
    }

    pub fn contains_key(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }

    pub fn get(&self, name: &str) -> Option<&Nbt> {
        self.0.get(name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Nbt> {
        self.0.get_mut(name)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn skip_content<R>(reader: &mut NbtReadHelper<R>) -> Result<(), Error>
    where
        R: Read,
    {
        loop {
            let tag_id = match reader.get_u8_be() {
                Ok(id) => id,
                Err(err) => match err {
                    Error::Incomplete(err) => match err.kind() {
                        ErrorKind::UnexpectedEof => break,
                        _ => return Err(Error::Incomplete(err)),
                    },
                    _ => return Err(err),
                },
            };
            if tag_id == END_ID {
                break;
            }

            let _name = get_nbt_string(reader)?;
            Nbt::skip_data(reader, tag_id)?;
        }
        Ok(())
    }

    pub fn deserialize_content<R>(reader: &mut NbtReadHelper<R>) -> Result<Self, Error>
    where
        R: Read,
    {
        Self::deserialize_content_at(reader, 0)
    }

    pub(crate) fn deserialize_content_at<R>(
        reader: &mut NbtReadHelper<R>,
        depth: usize,
    ) -> Result<Self, Error>
    where
        R: Read,
    {
        let mut compound = Self::new();
        loop {
            let tag_id = reader.get_u8_be()?;
            if tag_id == END_ID {
                break;
            }

            let name = get_nbt_string(reader)?;
            let tag = Nbt::deserialize_data_at(reader, tag_id, depth)?;
            compound.insert(name, tag);
        }
        Ok(compound)
    }

    pub fn serialize_content<W>(&self, w: &mut WriteAdaptor<W>) -> Result<(), Error>
    where
        W: Write,
    {
        for (name, tag) in &self.0 {
            w.write_u8_be(tag.get_type_id())?;
            let name_bytes = cesu8::to_java_cesu8(name);
            w.write_u16_be(name_bytes.len() as u16)?;
            w.write_slice(&name_bytes)?;
            tag.serialize_data(w)?;
        }
        w.write_u8_be(END_ID)?;
        Ok(())
    }
}

impl From<NbtCompound> for Nbt {
    fn from(value: NbtCompound) -> Self {
        Nbt::Compound(value)
    }
}
