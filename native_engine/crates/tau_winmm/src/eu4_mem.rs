use crate::win32 as win;
use std::{
    collections::{HashMap, HashSet},
    mem::size_of,
    ptr,
};
use tau_bridge_api::{Eu4Date, ProvinceInput, MAX_PROVINCE_ID};

const GAME_STATE: usize = 0x233FE78;
const COUNTRY_MANAGER: usize = 0x233D8D0;
const SET_VARIABLE: usize = 0xD7C450;
const GET_VARIABLE: usize = 0xD7C3B0;
const UI_CLIENT_VTABLE: usize = 0x1CB8460;
const VIEW_IS_VISIBLE: usize = 0x1348370;
const PROVINCE_STRIDE: usize = 0x2E10;
const PROVINCE_ID: usize = 0x20;
const PROVINCE_VARIABLES: usize = 0x238;
const COUNTRY_VARIABLES: usize = 0x330;
pub(crate) const MAX_RPC_BYTES: usize = 1024;

fn read<T: Copy>(base: usize, offset: usize) -> Option<T> {
    if base < 0x10000 {
        return None;
    }
    unsafe { win::read(base.checked_add(offset)?) }
}

pub(crate) struct Image {
    pub base: usize,
    size: usize,
}

impl Image {
    pub fn current() -> Option<Self> {
        let base = unsafe { win::GetModuleHandleW(ptr::null()) } as usize;
        if read::<u16>(base, 0)? != 0x5a4d {
            return None;
        }
        let pe = read::<u32>(base, 0x3c)? as usize;
        if !(0x40..=0x1000).contains(&pe)
            || read::<u32>(base, pe)? != 0x4550
            || read::<u16>(base, pe + 4)? != 0x8664
            || read::<u16>(base, pe + 24)? != 0x20b
        {
            return None;
        }
        let size = read::<u32>(base, pe + 24 + 56)? as usize;
        base.checked_add(size)?;
        Some(Self { base, size })
    }

    pub fn at(&self, rva: usize, len: usize) -> Option<usize> {
        (rva.checked_add(len)? <= self.size).then(|| self.base + rva)
    }

    pub fn code(&self, rva: usize, len: usize) -> Option<usize> {
        let address = self.at(rva, len)?;
        let region = win::region(address)?;
        (region.allocation_base == self.base
            && region.kind == win::MEM_IMAGE
            && region.state == win::MEM_COMMIT
            && matches!(region.protect, 0x20 | 0x40 | 0x80)
            && address.checked_add(len)? <= region.base_address.checked_add(region.region_size)?)
        .then_some(address)
    }
}

pub(crate) struct World {
    gs: usize,
    base: usize,
    count: usize,
    pub date: Eu4Date,
}

impl World {
    pub fn read(image: &Image) -> Option<Self> {
        let gs: usize = read(image.base, GAME_STATE)?;
        let base: usize = read(gs, 0x1CA8)?;
        let start: usize = read(gs, 0x1C90)?;
        let end: usize = read(gs, 0x1C98)?;
        let size = end.checked_sub(start)?;
        let count = (size / 8).min(MAX_PROVINCE_ID);
        if start < 0x10000 || base < 0x10000 || size % 8 != 0 || count <= 1 {
            return None;
        }
        base.checked_add(count * PROVINCE_STRIDE)?;
        let date = decode_date(read(gs, 0x1DD0)?)?;
        Some(Self {
            gs,
            base,
            count,
            date,
        })
    }

    pub fn identity(&self) -> (usize, usize) {
        (self.gs, self.base)
    }

    fn province(&self, id: u16) -> Option<usize> {
        let index = usize::from(id);
        if index == 0 || index >= self.count {
            return None;
        }
        let address = self.base + index * PROVINCE_STRIDE;
        (read::<i32>(address, PROVINCE_ID)? == i32::from(id)).then_some(address)
    }

    pub fn province_variables(&self, id: u16) -> Option<usize> {
        Some(self.province(id)? + PROVINCE_VARIABLES)
    }

    pub fn scope_province(&self, scope: usize) -> Option<u16> {
        let id = u16::try_from(read::<i32>(scope, 0x28)?).ok()?;
        self.province(id).map(|_| id)
    }

    pub fn selected_province(&self, image: &Image) -> Option<u16> {
        let client: usize = read(self.gs, 0x1E00)?;
        if read::<usize>(client, 0)? != image.at(UI_CLIENT_VTABLE, size_of::<usize>())? {
            return None;
        }
        let manager = read(client, 0x1220)?;
        let view = read(manager, 0x10)?;
        let vtable = read(view, 0)?;
        let visible = image.code(VIEW_IS_VISIBLE, 1)?;
        if read::<usize>(vtable, 0x40)? != visible
            || (unsafe { win::guarded_call(visible, [view, 0, 0]) }? as u8) == 0
        {
            return None;
        }
        let selected = read(view, 0x958)?;
        let id = u16::try_from(read::<i32>(selected, PROVINCE_ID)?).ok()?;
        (self.province(id)? == selected).then_some(id)
    }
}

fn decode_date(raw_hours: i32) -> Option<Eu4Date> {
    raw_hours.checked_sub(Eu4Date::EPOCH_1_1_1_HOURS)?;
    Some(Eu4Date::from_raw_hours(raw_hours))
}

#[derive(Default)]
pub(crate) struct ScanBuffer {
    raw: Vec<RawProvince>,
    pub inputs: Vec<ProvinceInput>,
    goods: HashMap<usize, i32>,
    pub tags: HashSet<u64>,
}

#[derive(Default, Clone, Copy)]
struct RawProvince {
    input: ProvinceInput,
    trade_object: usize,
}

impl ScanBuffer {
    pub fn scan(&mut self, world: &World) -> bool {
        self.raw.resize(world.count, RawProvince::default());
        self.inputs.clear();
        self.goods.clear();
        self.tags.clear();
        let Some(count) = (unsafe {
            win::guarded_call(
                scan_provinces as *const () as usize,
                [world.base, world.count, self.raw.as_mut_ptr() as usize],
            )
        }) else {
            return false;
        };
        if count == 0 {
            return false;
        }
        self.inputs.reserve(count);
        for entry in &self.raw[..count] {
            let mut input = entry.input;
            if entry.trade_object != 0 {
                input.trade_good_id = *self
                    .goods
                    .entry(entry.trade_object)
                    .or_insert_with(|| read(entry.trade_object, 0x10).unwrap_or(-1));
            }
            self.tags.extend(
                [input.owner_tag, input.controller_tag]
                    .into_iter()
                    .filter(|&tag| tag != 0),
            );
            self.inputs.push(input);
        }
        true
    }
}

// A single SEH boundary covers the dense fixed-offset scan. This function
// allocates nothing, has no drops, and calls no game functions. The caller
// discards the entire batch if a page faults.
unsafe extern "system" fn scan_provinces(
    base: usize,
    count: usize,
    out: *mut RawProvince,
) -> usize {
    let mut written = 0;
    for index in 1..count {
        let province = (base + index * PROVINCE_STRIDE) as *const u8;
        let i32_at = |offset| ptr::read_unaligned(province.add(offset).cast::<i32>());
        let u64_at = |offset| ptr::read_unaligned(province.add(offset).cast::<u64>());
        if i32_at(PROVINCE_ID) != index as i32 {
            continue;
        }
        out.add(written).write(RawProvince {
            input: ProvinceInput {
                province_id: index as u16,
                is_city: i32_at(0x958) & 0x10 != 0,
                base_manpower_fp: i32_at(0x3E0),
                base_tax_fp: i32_at(0x3E4),
                base_production_fp: i32_at(0x3E8),
                local_autonomy_fp: i32_at(0x428),
                devastation_fp: i32_at(0x42C),
                owner_tag: u64_at(0x468),
                controller_tag: u64_at(0x470),
                trade_good_id: -1,
                proximity_fp: -1,
                bldg_econ: None,
                bldg_civic: None,
            },
            trade_object: u64_at(0x458) as usize,
        });
        written += 1;
    }
    written
}

pub(crate) struct CountryTable(usize);

impl CountryTable {
    pub fn read(image: &Image) -> Option<Self> {
        let manager = read(image.base, COUNTRY_MANAGER)?;
        let table = read(manager, 0x118)?;
        (table >= 0x10000).then_some(Self(table))
    }

    pub fn variables(&self, tag: u64, observed_tags: &HashSet<u64>) -> Option<usize> {
        // The ABI specifies a signed slot and no table length. Restrict writes
        // to tags observed in the current snapshot and bound the pointer slot
        // to the table's mapped allocation.
        if !observed_tags.contains(&tag) {
            return None;
        }
        let index = ((tag >> 32) as i16).try_into().ok()?;
        let offset = usize::checked_mul(index, size_of::<usize>())?;
        let table_region = win::region(self.0)?;
        let slot = self.0.checked_add(offset)?;
        let slot_region = win::region(slot)?;
        if table_region.allocation_base != slot_region.allocation_base
            || slot_region.state != win::MEM_COMMIT
            || slot.checked_add(size_of::<usize>())?
                > slot_region
                    .base_address
                    .checked_add(slot_region.region_size)?
        {
            return None;
        }
        let country: usize = read(self.0, offset)?;
        (country >= 0x10000)
            .then(|| country.checked_add(COUNTRY_VARIABLES))
            .flatten()
    }
}

#[repr(C)]
union StringStorage {
    inline: [u8; 16],
    heap: *mut u8,
}

#[repr(C)]
pub(crate) struct MsvcString {
    storage: StringStorage,
    len: usize,
    cap: usize,
}

const _: () = {
    assert!(size_of::<MsvcString>() == 32);
    assert!(std::mem::offset_of!(MsvcString, len) == 0x10);
    assert!(std::mem::offset_of!(MsvcString, cap) == 0x18);
};

// Long strings own a Rust allocation and native SetVariable borrows the key
// synchronously. The allocation can move between threads with its owner.
unsafe impl Send for MsvcString {}

impl MsvcString {
    pub fn from_str(s: &str) -> Self {
        let len = s.len();
        if len < 16 {
            let mut inline = [0; 16];
            inline[..len].copy_from_slice(s.as_bytes());
            Self {
                storage: StringStorage { inline },
                len,
                cap: 15,
            }
        } else {
            let mut bytes = Vec::with_capacity(len + 1);
            bytes.extend_from_slice(s.as_bytes());
            bytes.push(0);
            let heap = Box::into_raw(bytes.into_boxed_slice()).cast::<u8>();
            Self {
                storage: StringStorage { heap },
                len,
                cap: len,
            }
        }
    }
}

impl Drop for MsvcString {
    fn drop(&mut self) {
        if self.cap >= 16 {
            unsafe {
                drop(Box::from_raw(ptr::slice_from_raw_parts_mut(
                    self.storage.heap,
                    self.len + 1,
                )));
            }
        }
    }
}

pub(crate) enum Script<'a> {
    PassThrough,
    Unreadable,
    InvalidTau,
    Tau(&'a str),
}

pub(crate) fn script(object: usize, buffer: &mut [u8; MAX_RPC_BYTES]) -> Script<'_> {
    let count = unsafe {
        win::guarded_call(
            copy_tau_script as *const () as usize,
            [object, buffer.as_mut_ptr() as usize, 0],
        )
    };
    match count {
        Some(0) => Script::PassThrough,
        None if !buffer.starts_with(b"TAU:") => Script::Unreadable,
        Some(len) if (4..=buffer.len()).contains(&len) => {
            std::str::from_utf8(&buffer[..len]).map_or(Script::InvalidTau, Script::Tau)
        }
        _ => Script::InvalidTau,
    }
}

unsafe extern "system" fn copy_tau_script(object: usize, output: *mut u8, _: usize) -> usize {
    if object < 0x10000 || object > usize::MAX - 0x58 {
        return MAX_RPC_BYTES + 2;
    }
    let string = (object + 0x38) as *const u8;
    let len = ptr::read_unaligned(string.add(0x10).cast::<usize>());
    let cap = ptr::read_unaligned(string.add(0x18).cast::<usize>());
    if len < 4 || len > cap {
        return 0;
    }
    let storage = if cap < 16 {
        string
    } else {
        ptr::read_unaligned(string.cast::<*const u8>())
    };
    if (storage as usize) < 0x10000 || ptr::read_unaligned(storage.cast::<[u8; 4]>()) != *b"TAU:" {
        return 0;
    }
    ptr::copy_nonoverlapping(b"TAU:".as_ptr(), output, 4);
    if len > MAX_RPC_BYTES || (storage as usize).checked_add(len).is_none() {
        return MAX_RPC_BYTES + 1;
    }
    ptr::copy_nonoverlapping(storage.add(4), output.add(4), len - 4);
    len
}

pub(crate) struct Variables {
    set: usize,
    get: usize,
    keys: HashMap<&'static str, MsvcString>,
}

impl Variables {
    pub fn new(image: &Image) -> Option<Self> {
        Some(Self {
            set: image.code(SET_VARIABLE, 1)?,
            get: image.code(GET_VARIABLE, 1)?,
            keys: HashMap::new(),
        })
    }

    pub fn write(&mut self, list: usize, key: &'static str, value: i32) -> bool {
        let key = self
            .keys
            .entry(key)
            .or_insert_with(|| MsvcString::from_str(key));
        unsafe {
            win::guarded_call(
                self.set,
                [
                    list,
                    key as *const MsvcString as usize,
                    &value as *const i32 as usize,
                ],
            )
        }
        .is_some()
    }

    #[allow(dead_code)]
    pub fn read(&mut self, list: usize, key: &'static str) -> Option<i32> {
        let key = self
            .keys
            .entry(key)
            .or_insert_with(|| MsvcString::from_str(key));
        let mut value = 0i32;
        let output = &mut value as *mut i32 as usize;
        let returned = unsafe {
            win::guarded_call(self.get, [list, output, key as *const MsvcString as usize])
        }?;
        (returned == output).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msvc_string_sso_and_heap_are_nul_terminated() {
        let short = MsvcString::from_str("123456789012345");
        assert_eq!((short.len, short.cap), (15, 15));
        assert_eq!(unsafe { short.storage.inline }, *b"123456789012345\0");
        let long = MsvcString::from_str("1234567890123456");
        assert_eq!((long.len, long.cap), (16, 16));
        assert_eq!(
            unsafe { std::slice::from_raw_parts(long.storage.heap, 17) },
            b"1234567890123456\0"
        );
    }

    #[test]
    fn eu4_date_handles_epoch_and_month_boundary() {
        let epoch = Eu4Date::EPOCH_1_1_1_HOURS;
        let january = decode_date(epoch + 143 + 1443 * 8760).unwrap();
        let february = decode_date(epoch + (1443 * 365 + 31) * 24).unwrap();
        assert_eq!((january.year, january.month, january.day), (1444, 1, 6));
        assert_eq!((february.year, february.month, february.day), (1444, 2, 1));
        assert_eq!(february.year_month_key(), january.year_month_key() + 1);
        assert!(decode_date(i32::MIN).is_none());
    }

    #[test]
    fn unreadable_pointer_is_recovered_by_seh() {
        let mut buffer = [0; MAX_RPC_BYTES];
        assert!(matches!(script(0x10000, &mut buffer), Script::Unreadable));
        let mut fake = [0u8; 0x58];
        fake[0x48..0x50].copy_from_slice(&8usize.to_ne_bytes());
        fake[0x50..0x58].copy_from_slice(&15usize.to_ne_bytes());
        fake[0x38..0x40].copy_from_slice(b"TAU:INIT");
        assert!(matches!(
            script(fake.as_ptr() as usize, &mut buffer),
            Script::Tau("TAU:INIT")
        ));
    }
}
