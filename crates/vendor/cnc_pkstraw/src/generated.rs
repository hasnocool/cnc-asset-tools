fn byte_swap_32(value: u32) -> u32 {
    (value >> 24) | ((value >> 8) & 0x0000_FF00) | ((value << 8) & 0x00FF_0000) | (value << 24)
}

// Big-endian load of one message word. `index` counts words, because the
// original walks `int32_t const * data`; the byte address is index*4.
unsafe fn block_word(data: *const u8, index: i32) -> u32 {
    let i = (index as usize) * 4;
    (unsafe { *data.add(i) } as u32) << 24
        | (unsafe { *data.add(i + 1) } as u32) << 16
        | (unsafe { *data.add(i + 2) } as u32) << 8
        | (unsafe { *data.add(i + 3) } as u32)
}

use std::ffi::{c_char, c_void};
#[repr(C)]

pub struct Straw {
    pub ChainTo: *mut Straw,
    pub ChainFrom: *mut Straw,

    /// A source straw's buffer state; null for every other segment.
    pub Source: *mut c_void,
    /// Dispatch tag (base prefix): which implementation actually backs this segment.
    pub Kind: StrawKind,

}
impl Straw {
pub unsafe fn Get_From_4(this: *mut Self, pipe: *mut Straw) {
        (unsafe { (*this).Get_From_3((pipe)) });
    }
unsafe fn Get_From_3(&mut self, straw: *mut Straw) {
        if ((self.ChainTo) != (straw)) {
            if (!((straw).is_null())) && (!(((*straw).ChainFrom).is_null())) {
                (unsafe { (*(*straw).ChainFrom).Get_From_3(std::ptr::null_mut()) });
                (*straw).ChainFrom = std::ptr::null_mut();
            }
            if !((self.ChainTo).is_null()) {
                (*self.ChainTo).ChainFrom = std::ptr::null_mut();
            }
            self.ChainTo = straw;
            if !((self.ChainTo).is_null()) {
                (*self.ChainTo).ChainFrom = (self as *mut Straw);
            }
        }
    }
unsafe fn Get(&mut self, mut source: *mut c_void, mut slen: i32) -> i32 {
        if !((self.ChainTo).is_null()) {
            return (unsafe { straw_dispatch_Get((self.ChainTo), source, slen) });
        }
        return (0);
    }
}
pub unsafe fn XMP_Digits_To_Bits_1(mut digits: i32) -> i32 {
    return ((digits) << (5));
}
pub unsafe fn XMP_Bits_To_Digits_2(mut bits: i32) -> i32 {
    return (((bits) + ((32) - (1))) / (32));
}
pub unsafe fn XMP_Bits_To_Mask_3(mut bits: i32) -> u32 {
    if !(bits != 0) {
        return ((0) as u32);
    }
    return (((1) << (((bits) - (1)) % (32))) as u32);
}
pub unsafe fn XMP_Is_Negative_4(mut r: *const u32, mut precision: i32) -> bool {
    return (((*(r.offset(((precision) - (1)) as isize))) as i32) < (0));
}
pub unsafe fn XMP_Test_Eq_Int_5(mut r: *const u32, mut i: i32, mut p: i32) -> bool {
    return (((*r) == (i as u32)) && ((unsafe { XMP_Significance_6(r, p) }) <= (1)));
}
pub unsafe fn XMP_Set_Bit_7(mut r: *mut u32, mut bit: u32) {
    (*r.offset(((bit) >> (5)) as isize)) |= ((1_u32) << ((bit) & (((32) - (1)) as u32)));
}
pub unsafe fn XMP_Test_Bit_8(mut r: *const u32, mut bit: u32) -> bool {
    return (((*r.offset(((bit) >> (5)) as isize)) & ((1_u32) << ((bit) & (((32) - (1)) as u32))))
        != 0);
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct Int_64_ {
    reg: [u32; 64],
}
pub static Error_9: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
impl Int_64_ {
pub unsafe fn construct_1(this: *mut Self, mut value: u32) {
        (&raw mut (*this).reg).write([0_u32; 64]);
        (unsafe { XMP_Init_13((&mut (*this).reg[(0) as usize] as *mut u32), value, 64) });
    }
pub unsafe fn to_pmutu32(this: *mut Self) -> *mut u32 {
        return (&mut (*this).reg[(0) as usize] as *mut u32);
    }
pub unsafe fn to_pconstu32(this: *const Self) -> *const u32 {
        return (&(*this).reg[(0) as usize] as *const u32);
    }
pub unsafe fn BitCount(this: *const Self) -> i32 {
        return ((unsafe { XMP_Count_Bits_21((&(*this).reg[(0) as usize] as *const u32), 64) })
            as i32);
    }
pub unsafe fn exp_b_mod_c(this: *const Self, e: *const Int_64_, m: *const Int_64_) -> Int_64_ {
        let mut result: Int_64_ = std::mem::zeroed();
        {
        let _e = Error_9.get_or_init(|| 0_i32);
        unsafe { *(&raw const *_e as *mut i32) = (unsafe {
            let _exponent_ptr: *const u32 = (unsafe { Int_64_::to_pconstu32(&raw const (*e)) });
            let _modulus: *const u32 = (unsafe { Int_64_::to_pconstu32(&raw const (*m)) });
            xmp_exponent_mod_22(
                (unsafe { Int_64_::to_pmutu32(&raw mut result) }),
                (&(*this).reg[(0) as usize] as *const u32),
                _exponent_ptr,
                _modulus,
                64,
            ) } );
        }
    }
        return result;
    }
pub unsafe fn DEREncode(this: *const Self, mut output: *mut u8) -> i32 {
        return (unsafe {
            XMP_DER_Encode_23((&(*this).reg[(0) as usize] as *const u32), output, 64)
        });
    }
pub unsafe fn DERDecode(this: *mut Self, mut input: *const u8) {
        (unsafe { XMP_DER_Decode_24((&mut (*this).reg[(0) as usize] as *mut u32), input, 64) });
    }
}
impl Default for Int_64_ {
    fn default() -> Self {
        unsafe { Int_64_ { reg: [0_u32; 64] } }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct PKey {
    Modulus: Int_64_,
    Exponent: Int_64_,
    BitPrecision: i32,
}
impl PKey {
pub unsafe fn Plain_Block_Size(this: *const Self) -> i32 {
        return ((((*this).BitPrecision) - (1)) / (8));
    }
pub unsafe fn Crypt_Block_Size(this: *const Self) -> i32 {
        return ((unsafe { PKey::Plain_Block_Size(this) }) + (1));
    }
pub unsafe fn Block_Count(this: *const Self, mut plaintext_length: i32) -> i32 {
        return ((((plaintext_length) - (1)) / (unsafe { PKey::Plain_Block_Size(this) })) + (1));
    }
pub unsafe fn Fast_Exponent() -> u32 {
        return (65537_u32);
    }
pub unsafe fn construct_1(
        this: *mut Self,
        mut exponent: *const c_void,
        mut modulus: *const c_void,
    ) {
        
        
        (&raw mut (*this).BitPrecision).write(0_i32);
        (unsafe {
            Int_64_::DERDecode(&raw mut (*this).Modulus, (modulus as *mut u8).cast_const())
        });
        (unsafe {
            Int_64_::DERDecode(
                &raw mut (*this).Exponent,
                (exponent as *mut u8).cast_const(),
            )
        });
        (*this).BitPrecision = ((unsafe { Int_64_::BitCount(&raw const (*this).Modulus) }) - (1));
    }
pub unsafe fn Encode_Modulus(this: *const Self, mut buffer: *mut c_void) -> i32 {
        if (buffer).is_null() {
            return (0);
        }
        return (unsafe { Int_64_::DEREncode(&raw const (*this).Modulus, (buffer as *mut u8)) });
    }
pub unsafe fn Encode_Exponent(this: *const Self, mut buffer: *mut c_void) -> i32 {
        if (buffer).is_null() {
            return (0);
        }
        return (unsafe { Int_64_::DEREncode(&raw const (*this).Exponent, (buffer as *mut u8)) });
    }
pub unsafe fn Decode_Modulus(this: *mut Self, mut buffer: *mut c_void) {
        (unsafe { Int_64_::DERDecode(&raw mut (*this).Modulus, (buffer as *mut u8).cast_const()) });
        (*this).BitPrecision = ((unsafe { Int_64_::BitCount(&raw const (*this).Modulus) }) - (1));
    }
pub unsafe fn Decode_Exponent(this: *mut Self, mut buffer: *mut c_void) {
        (unsafe {
            Int_64_::DERDecode(&raw mut (*this).Exponent, (buffer as *mut u8).cast_const())
        });
    }
pub unsafe fn Generate(
        random: *mut Straw,
        mut bits: i32,
        fastkey: *mut PKey,
        slowkey: *mut PKey,
    ) {
        (*fastkey);
        (*slowkey);
    }
pub unsafe fn Encrypt(
        this: *const Self,
        mut source: *const c_void,
        mut slen: i32,
        mut dest: *mut c_void,
    ) -> i32 {
        let mut total: i32 = 0;
        'loop_: while ((slen) >= (unsafe { PKey::Plain_Block_Size(this) })) {
            let mut temp: Int_64_ = {
                let mut __v: Int_64_ = std::mem::zeroed();
                Int_64_::construct_1(&raw mut __v, 0_u32);
                __v
            };
            {
                let mut __tmp_0 = { ((&mut temp as *mut Int_64_) as *mut c_void) };
                let mut __tmp_1 = { ((unsafe { PKey::Plain_Block_Size(this) }) as usize) };
                if __tmp_1 != 0 {
                    ::std::ptr::copy_nonoverlapping(source, __tmp_0, __tmp_1)
                }
                __tmp_0
            };
            temp = (unsafe {
                let _e: *const Int_64_ = &(*this).Exponent;
                let _m: *const Int_64_ = &(*this).Modulus;
                Int_64_::exp_b_mod_c(&raw const temp, _e, _m)
            });
            {
                let mut __tmp_2 = { ((&mut temp as *mut Int_64_) as *const c_void) };
                let mut __tmp_3 = { ((unsafe { PKey::Crypt_Block_Size(this) }) as usize) };
                if __tmp_3 != 0 {
                    ::std::ptr::copy_nonoverlapping(__tmp_2, dest, __tmp_3)
                }
                dest
            };
            slen -= (unsafe { PKey::Plain_Block_Size(this) });
            source = ((source as *mut c_char)
                .offset((unsafe { PKey::Plain_Block_Size(this) }) as isize)
                as *const c_void);
            dest = ((dest as *mut c_char)
                .offset((unsafe { PKey::Crypt_Block_Size(this) }) as isize)
                as *mut c_void);
            total += (unsafe { PKey::Crypt_Block_Size(this) });
        }
        return (total);
    }
pub unsafe fn Decrypt(
        this: *const Self,
        mut source: *const c_void,
        mut slen: i32,
        mut dest: *mut c_void,
    ) -> i32 {
        let mut total: i32 = 0;
        let mut temp: Int_64_ = std::mem::zeroed();
        'loop_: while ((slen) >= (unsafe { PKey::Crypt_Block_Size(this) })) {
            temp = {
                let mut __v: Int_64_ = std::mem::zeroed();
                Int_64_::construct_1(&raw mut __v, 0_u32);
                __v
            };
            {
                let mut __tmp_4 = { ((&mut temp as *mut Int_64_) as *mut c_void) };
                let mut __tmp_5 = { ((unsafe { PKey::Crypt_Block_Size(this) }) as usize) };
                if __tmp_5 != 0 {
                    ::std::ptr::copy_nonoverlapping(source, __tmp_4, __tmp_5)
                }
                __tmp_4
            };
            temp = (unsafe {
                let _e: *const Int_64_ = &(*this).Exponent;
                let _m: *const Int_64_ = &(*this).Modulus;
                Int_64_::exp_b_mod_c(&raw const temp, _e, _m)
            });
            {
                let mut __tmp_6 = { ((&mut temp as *mut Int_64_) as *const c_void) };
                let mut __tmp_7 = { ((unsafe { PKey::Plain_Block_Size(this) }) as usize) };
                if __tmp_7 != 0 {
                    ::std::ptr::copy_nonoverlapping(__tmp_6, dest, __tmp_7)
                }
                dest
            };
            slen -= (unsafe { PKey::Crypt_Block_Size(this) });
            source = ((source as *mut c_char)
                .offset((unsafe { PKey::Crypt_Block_Size(this) }) as isize)
                as *const c_void);
            dest = ((dest as *mut c_char)
                .offset((unsafe { PKey::Plain_Block_Size(this) }) as isize)
                as *mut c_void);
            total += (unsafe { PKey::Plain_Block_Size(this) });
        }
        return (total);
    }
}
impl Default for PKey {
    fn default() -> Self {
        unsafe {
            {
                let mut __v: PKey = std::mem::zeroed();
                
                __v
            }
        }
    }
}
pub type anon_14 = u32;
pub const anon_14_SIGNIFICANT_BITS: anon_14 = 15;
pub type anon_15 = u32;
pub const anon_15_MULT_CONSTANT: anon_15 = 1103515245;
pub const anon_15_ADD_CONSTANT: anon_15 = 12345;
pub const anon_15_THROW_AWAY_BITS: anon_15 = 10;
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct RandomClass {
    pub Seed: u64,
}
impl RandomClass {
pub unsafe fn to_i32(this: *mut Self) -> i32 {
        return (unsafe { RandomClass::operator_call_3(this) });
    }
pub unsafe fn construct(this: *mut Self, mut seed: u32) {
        (&raw mut (*this).Seed).write((seed as u64));
    }
pub unsafe fn operator_call_3(this: *mut Self) -> i32 {
        (*this).Seed = (((*this).Seed).wrapping_mul((anon_15_MULT_CONSTANT as u64)))
            .wrapping_add((anon_15_ADD_CONSTANT as u64));
        return (((((*this).Seed) >> (anon_15_THROW_AWAY_BITS as i32))
            & ((!((!0) << (anon_14_SIGNIFICANT_BITS as i32))) as u64)) as i32);
    }
pub unsafe fn operator_call_4(this: *mut Self, mut minval: i32, mut maxval: i32) -> i32 {
        if ((minval) == (maxval)) {
            return (minval);
        }
        if ((minval) > (maxval)) {
            let mut temp: i32 = minval;
            minval = maxval;
            maxval = temp;
        }
        let mut magnitude: i32 = ((maxval) - (minval));
        let mut highbit: i32 = ((anon_14_SIGNIFICANT_BITS as i32) - (1));
        'loop_: while (((magnitude) & ((1) << (highbit))) == (0)) && ((highbit) > (0)) {
            highbit.postfix_dec();
        }
        let mut mask: i32 = (!((!0_i64) << ((highbit) + (1))) as i32);
        let mut pick: i32 = ((magnitude) + (1));
        'loop_: while ((pick) > (magnitude)) {
            pick = ((unsafe { RandomClass::operator_call_3(this) }) & (mask));
        }
        return ((pick) + (minval));
    }
}
#[repr(C)]

pub struct RandomStraw {
    pub ChainTo: *mut Straw,
    pub ChainFrom: *mut Straw,

    /// A source straw's buffer state; null for every other segment.
    pub Source: *mut c_void,
    /// Dispatch tag (base prefix): which implementation actually backs this segment.
    pub Kind: StrawKind,
    SeedBits: i32,
    Current: i32,
    Random: [RandomClass; 32],
}
pub type anon_16 = u32;
pub const anon_16_MAX_KEY_LENGTH: anon_16 = 56;
pub type anon_17 = u32;
pub const anon_17_ROUNDS: anon_17 = 16;
pub const anon_17_BYTES_PER_BLOCK: anon_17 = 8;
#[repr(C)]
#[derive(Clone)]
pub struct BlowfishEngine {
    IsKeyed: bool,
    P_Encrypt: [u32; 18],
    P_Decrypt: [u32; 18],
    bf_S: [[u32; 256]; 4],
}
pub type BlowStraw_CryptControl = u32;
pub const BlowStraw_CryptControl_ENCRYPT: BlowStraw_CryptControl = 0;
pub const BlowStraw_CryptControl_DECRYPT: BlowStraw_CryptControl = 1;
#[repr(C)]

pub struct BlowStraw {
    pub ChainTo: *mut Straw,
    pub ChainFrom: *mut Straw,

    /// A source straw's buffer state; null for every other segment.
    pub Source: *mut c_void,
    /// Dispatch tag (base prefix): which implementation actually backs this segment.
    pub Kind: StrawKind,
    BF: *mut BlowfishEngine,
    Buffer: [c_char; 8],
    Counter: i32,
    Control: BlowStraw_CryptControl,
}
impl BlowStraw {
pub unsafe fn construct(this: *mut Self, mut control: BlowStraw_CryptControl) {
        (&raw mut (*this).BF).write(std::ptr::null_mut());
        (&raw mut (*this).Buffer).write([(0 as c_char); 8]);
        (&raw mut (*this).Counter).write(0);
        (&raw mut (*this).Control).write(control);
        (&raw mut (*this).Kind).write(StrawKind::BlowStraw);
    }
pub unsafe fn Key(this: *mut Self, mut key: *const c_void, mut length: i32) {
        if ((*this).BF).is_null() {
            (*this).BF = {
                let __p: *mut BlowfishEngine = Box::leak(Box::new(std::mem::zeroed()));
                
                __p
            };
        }
        assert!(!(((*this).BF).is_null()));
        if !(((*this).BF).is_null()) {
            (unsafe { BlowfishEngine::Submit_Key(&raw mut (*(*this).BF), key, length) });
        }
    }
pub unsafe fn Get(&mut self, mut source: *mut c_void, mut slen: i32) -> i32 {
        let chain: *mut Straw = unsafe { std::ptr::from_mut(self).cast::<Straw>() };
        
        if ((source).is_null()) || ((slen) <= (0)) {
            return (0);
        }
        if (self.BF).is_null() {
            return (unsafe { Straw::Get(&mut *chain, source, slen) });
        }
        let mut total: i32 = 0;
        'loop_: while ((slen) > (0)) {
            if ((self.Counter) > (0)) {
                let sublen: i32 = if ((slen) < (self.Counter)) {
                    slen
                } else {
                    self.Counter
                };
                {
                    let mut __tmp_0 = {
                        ((&mut self.Buffer[((::std::mem::size_of::<[c_char; 8]>() as usize)
                            .wrapping_sub((self.Counter as usize)))]
                            as *mut c_char) as *const c_void)
                    };
                    let mut __tmp_1 = { (sublen as usize) };
                    if __tmp_1 != 0 {
                        ::std::ptr::copy_nonoverlapping(__tmp_0, source, __tmp_1)
                    }
                    source
                };
                self.Counter -= sublen;
                source = ((source as *mut c_char).offset((sublen) as isize)
                    as *mut c_void);
                slen -= sublen;
                total += sublen;
            }
            if ((slen) == (0)) {
                break;
            }
            let incount: i32 = (unsafe {
                let _buffer: *mut c_void =
                    (self.Buffer.as_mut_ptr() as *mut c_void);
                let _slen: i32 = (::std::mem::size_of::<[c_char; 8]>() as i32);
                Straw::Get(&mut *chain, _buffer, _slen)
            });
            if ((incount) == (0)) {
                break;
            }
            if ((incount as usize) == (::std::mem::size_of::<[c_char; 8]>())) {
                if ((self.Control as i32) == (BlowStraw_CryptControl_DECRYPT as i32)) {
                    (unsafe {
                        let _cyphertext: *const c_void =
                            (self.Buffer.as_mut_ptr() as *const c_void);
                        let _plaintext: *mut c_void =
                            (self.Buffer.as_mut_ptr() as *mut c_void);
                        BlowfishEngine::Decrypt(
                            &raw mut (*self.BF),
                            _cyphertext,
                            incount,
                            _plaintext,
                        )
                    });
                } else {
                    (unsafe {
                        let _plaintext: *const c_void =
                            (self.Buffer.as_mut_ptr() as *const c_void);
                        let _cyphertext: *mut c_void =
                            (self.Buffer.as_mut_ptr() as *mut c_void);
                        BlowfishEngine::Encrypt(
                            &raw mut (*self.BF),
                            _plaintext,
                            incount,
                            _cyphertext,
                        )
                    });
                }
            } else {
                {
                    let mut __tmp_2 = {
                        ((&mut self.Buffer[((::std::mem::size_of::<[c_char; 8]>() as usize)
                            .wrapping_sub((incount as usize)))]
                            as *mut c_char) as *mut c_void)
                    };
                    let mut __tmp_3 = { (self.Buffer.as_mut_ptr() as *const c_void) };
                    let mut __tmp_4 = { (incount as usize) };
                    if __tmp_4 != 0 {
                        ::std::ptr::copy(__tmp_3, __tmp_2, __tmp_4)
                    }
                    __tmp_2
                };
            }
            self.Counter = incount;
        }
        return (total);
    }
}
pub type PKStraw_CryptControl = u32;
pub const PKStraw_CryptControl_ENCRYPT: PKStraw_CryptControl = 0;
pub const PKStraw_CryptControl_DECRYPT: PKStraw_CryptControl = 1;
pub type anon_20 = u32;
pub const anon_20_BLOWFISH_KEY_SIZE: anon_20 = 56;
pub const anon_20_MAX_KEY_BLOCK_SIZE: anon_20 = 256;
#[repr(C)]

pub struct PKStraw {
    pub ChainTo: *mut Straw,
    pub ChainFrom: *mut Straw,

    /// A source straw's buffer state; null for every other segment.
    pub Source: *mut c_void,
    /// Dispatch tag (base prefix): which implementation actually backs this segment.
    pub Kind: StrawKind,
    IsGettingKey: bool,
    Rand: *mut RandomStraw,
    BF: BlowStraw,
    Control: PKStraw_CryptControl,
    CipherKey: *const PKey,
    Buffer: [c_char; 256],
    Counter: i32,
    BytesLeft: i32,
}
impl PKStraw {
pub unsafe fn construct(
        this: *mut Self,
        mut control: PKStraw_CryptControl,
        rnd: *mut RandomStraw,
    ) {
        (&raw mut (*this).Kind).write(StrawKind::PKStraw);
        (&raw mut (*this).IsGettingKey).write(true);
        (&raw mut (*this).Rand).write(rnd);
        BlowStraw::construct(
            &raw mut (*this).BF,
            if ((control as i32) == (PKStraw_CryptControl_ENCRYPT as i32)) {
                BlowStraw_CryptControl_ENCRYPT
            } else {
                BlowStraw_CryptControl_DECRYPT
            },
        );
        (&raw mut (*this).Control).write(control);
        (&raw mut (*this).CipherKey).write(std::ptr::null());
        (&raw mut (*this).Buffer).write([(0 as c_char); 256]);
        (&raw mut (*this).Counter).write(0);
        (&raw mut (*this).BytesLeft).write(0);
        (unsafe {
            let _pipe: *mut Straw =
                &mut (*this).BF as *mut BlowStraw as *mut Straw;
            Straw::Get_From_4(this as *mut PKStraw as *mut Straw, _pipe)
        });
    }
pub unsafe fn Key(this: *mut Self, mut key: *const PKey) {
        (*this).CipherKey = key;
        if !((key).is_null()) {
            (*this).IsGettingKey = true;
        }
        (*this).Counter = 0;
        (*this).BytesLeft = 0;
    }
pub unsafe fn Encrypted_Key_Length(this: *const Self) -> i32 {
        if ((*this).CipherKey).is_null() {
            return (0);
        }
        return ((unsafe {
            PKey::Block_Count(
                &raw const (*(*this).CipherKey),
                (anon_20_BLOWFISH_KEY_SIZE as i32),
            )
        }) * (unsafe { PKey::Crypt_Block_Size(&raw const (*(*this).CipherKey)) }));
    }
pub unsafe fn Plain_Key_Length(this: *const Self) -> i32 {
        if ((*this).CipherKey).is_null() {
            return (0);
        }
        return ((unsafe {
            PKey::Block_Count(
                &raw const (*(*this).CipherKey),
                (anon_20_BLOWFISH_KEY_SIZE as i32),
            )
        }) * (unsafe { PKey::Plain_Block_Size(&raw const (*(*this).CipherKey)) }));
    }
pub unsafe fn Get_From_2(&mut self, straw: *mut Straw) {
        let chain: *mut Straw = unsafe { std::ptr::from_mut(self).cast::<Straw>() };
        
        if ((self.BF.ChainTo) != (straw)) {
            if (!((straw).is_null())) && (!(((*straw).ChainFrom).is_null())) {
                (unsafe { (*(*straw).ChainFrom).Get_From_3(std::ptr::null_mut()) });
                (*straw).ChainFrom = std::ptr::null_mut();
            }
            if !((self.BF.ChainTo).is_null()) {
                (*self.BF.ChainTo).ChainFrom = std::ptr::null_mut();
            }
            self.BF.ChainTo = straw;
            self.BF.ChainFrom = (self as *mut PKStraw as *mut Straw);
            self.ChainTo = (&mut self.BF as *mut BlowStraw as *mut Straw);
            if !((self.BF.ChainTo).is_null()) {
                (*self.BF.ChainTo).ChainFrom = (self as *mut PKStraw as *mut Straw);
            }
        }
    }
pub unsafe fn Get_From_3(&mut self, straw: *mut Straw) {
        let chain: *mut Straw = unsafe { std::ptr::from_mut(self).cast::<Straw>() };
        
        (unsafe { self.Get_From_2((straw)) });
    }
pub unsafe fn Get(&mut self, mut source: *mut c_void, mut length: i32) -> i32 {
        let chain: *mut Straw = unsafe { std::ptr::from_mut(self).cast::<Straw>() };
        
        if (((source).is_null()) || ((length) < (1))) || ((self.CipherKey).is_null()) {
            return (unsafe { Straw::Get(&mut *chain, source, length) });
        }
        let mut total: i32 = 0;
        if self.IsGettingKey {
            if ((self.Control as i32) == (PKStraw_CryptControl_DECRYPT as i32)) {
                let mut cbuffer: [c_char; 256] = [(0 as c_char); 256];
                let got: i32 = (unsafe {
                    let _slen: i32 = (unsafe {
                        PKStraw::Encrypted_Key_Length((self as *mut PKStraw).cast_const())
                    });
                    Straw::Get(&mut *chain, (cbuffer.as_mut_ptr() as *mut c_void), _slen)
                });
                if ((got)
                    != (unsafe {
                        PKStraw::Encrypted_Key_Length((self as *mut PKStraw).cast_const())
                    }))
                {
                    return (0);
                }
                (unsafe {
                    let _dest: *mut c_void =
                        (self.Buffer.as_mut_ptr() as *mut c_void);
                    PKey::Decrypt(
                        &raw const (*self.CipherKey),
                        (cbuffer.as_mut_ptr() as *const c_void),
                        got,
                        _dest,
                    )
                });
                (unsafe {
                    let _key: *const c_void =
                        (self.Buffer.as_mut_ptr() as *const c_void);
                    BlowStraw::Key(&raw mut self.BF, _key, (anon_20_BLOWFISH_KEY_SIZE as i32))
                });
            } else {
                let mut buffer: [c_char; 256] = [(0 as c_char); 256];
                {
                    let mut __tmp_3 = { (buffer.as_mut_ptr() as *mut c_void) };
                    let mut byte_0 = __tmp_3 as *mut u8;
                    for offset in 0..::std::mem::size_of::<[c_char; 256]>() {
                        *byte_0.offset(offset as isize) = (('\0' as c_char) as i32) as u8;
                    }
                    __tmp_3
                };
                (unsafe {
                    (*self.Rand).Get(
                        (buffer.as_mut_ptr() as *mut c_void),
                        (anon_20_BLOWFISH_KEY_SIZE as i32),
                    )
                });
                self.Counter = {
                    self.BytesLeft = (unsafe {
                        let _slen: i32 = (unsafe {
                            PKStraw::Plain_Key_Length((self as *mut PKStraw).cast_const())
                        });
                        let _dest: *mut c_void =
                            (self.Buffer.as_mut_ptr() as *mut c_void);
                        PKey::Encrypt(
                            &raw const (*self.CipherKey),
                            (buffer.as_mut_ptr() as *const c_void),
                            _slen,
                            _dest,
                        )
                    });
                    self.BytesLeft
                };
                (unsafe {
                    BlowStraw::Key(
                        &raw mut self.BF,
                        (buffer.as_mut_ptr() as *const c_void),
                        (anon_20_BLOWFISH_KEY_SIZE as i32),
                    )
                });
            }
            self.IsGettingKey = false;
        }
        if ((self.BytesLeft) > (0)) {
            let tocopy: i32 = if ((length) < (self.BytesLeft)) {
                length
            } else {
                self.BytesLeft
            };
            {
                let mut __tmp_4 = {
                    ((&mut self.Buffer[((self.Counter) - (self.BytesLeft)) as usize]
                        as *mut c_char) as *const c_void)
                };
                let mut __tmp_5 = { (tocopy as usize) };
                if __tmp_5 != 0 {
                    ::std::ptr::copy_nonoverlapping(__tmp_4, source, __tmp_5)
                }
                source
            };
            source =
                ((source as *mut c_char).offset((tocopy) as isize) as *mut c_void);
            self.BytesLeft -= tocopy;
            length -= tocopy;
            total += tocopy;
        }
        total += (unsafe { Straw::Get(&mut *chain, source, length) });
        return (total);
    }
}

pub unsafe fn _Byte_Precision_25(mut value: u32) -> i32 {
    let mut byte_count: i32 = 0_i32;
    byte_count = (::std::mem::size_of::<u32>() as i32);
    'loop_: while (byte_count != 0) {
        'for_body: {
            if (((value) >> (((byte_count) - (1)) * (8))) != 0) {
                break 'loop_;
            }
        }
        byte_count.postfix_dec();
    }
    return (byte_count);
}
pub unsafe fn XMP_DER_Length_Encode_26(mut length: u32, mut output: *mut u8) -> i32 {
    assert!(!((output).is_null()));
    let mut header_length: i32 = 0;
    if ((length) <= (127_u32)) {
        (*output.offset((header_length.postfix_inc()) as isize)) = (length as u8);
    } else {
        (*output.offset((header_length.postfix_inc()) as isize)) =
            (((unsafe { _Byte_Precision_25(length) }) | (128)) as u8);
        {
            let mut byte_counter: i32 = (unsafe { _Byte_Precision_25(length) });
            'loop_: while (byte_counter != 0) {
                'for_body: {
                    (*output.offset((header_length.postfix_inc()) as isize)) =
                        (((length) >> (((byte_counter) - (1)) * (8))) as u8);
                }
                byte_counter.prefix_dec();
            }
        }
    }
    return (header_length);
}
pub unsafe fn XMP_DER_Encode_23(
    mut from: *const u32,
    mut output: *mut u8,
    mut precision: i32,
) -> i32 {
    assert!(!((from).is_null()));
    assert!(!((output).is_null()));
    assert!(((precision) > (0)));
    let mut buffer: [u8; 257] = [0_u8; 257];
    let mut header_count: i32 = 0;
    let mut number_count: u32 = (unsafe { XMP_Encode_27(buffer.as_mut_ptr(), from, precision) });
    (*output.offset((header_count.postfix_inc()) as isize)) = 2_u8;
    header_count += (unsafe {
        XMP_DER_Length_Encode_26(
            number_count,
            (&mut (*output.offset((header_count) as isize)) as *mut u8),
        )
    });
    {
        let mut __tmp_0 = {
            ((&mut (*output.offset((header_count) as isize)) as *mut u8) as *mut c_void)
        };
        let mut __tmp_1 = { (buffer.as_mut_ptr() as *const c_void) };
        let mut __tmp_2 = { (number_count as usize) };
        if __tmp_2 != 0 {
            ::std::ptr::copy_nonoverlapping(__tmp_1, __tmp_0, __tmp_2)
        }
        __tmp_0
    };
    return (((header_count as u32).wrapping_add(number_count)) as i32);
}
pub unsafe fn XMP_DER_Decode_24(mut result: *mut u32, mut input: *const u8, mut precision: i32) {
    assert!(!((result).is_null()));
    assert!(!((input).is_null()));
    assert!(((precision) > (0)));
    if (((*input.postfix_inc()) as i32) == (2)) {
        let mut byte_count: u32 = 0_u32;
        if ((((*input) as i32) & (128)) == (0)) {
            byte_count = ((*input.postfix_inc()) as u32);
        } else {
            let mut length: i32 = (((*input.postfix_inc()) as i32) & (127));
            if ((length) > (2)) {
                return;
            }
            byte_count = ((*input.postfix_inc()) as u32);
            if ((length) > (1)) {
                byte_count = (((byte_count) << (8)) | ((*input.postfix_inc()) as u32));
            }
        }
        if ((byte_count as usize)
            <= ((precision as usize).wrapping_mul((::std::mem::size_of::<u32>() as usize))))
        {
            (unsafe { XMP_Signed_Decode_28(result, input, (byte_count as i32), precision) });
        }
    }
}
pub unsafe fn XMP_Encode_29(
    mut to: *mut u8,
    mut tobytes: u32,
    mut from: *const u32,
    mut precision: i32,
) -> u32 {
    assert!(!((to).is_null()));
    assert!(!((from).is_null()));
    assert!(((tobytes) > (0_u32)));
    assert!(((precision) > (0)));
    let mut frombytes: u32 =
        (((precision as usize).wrapping_mul((::std::mem::size_of::<u32>() as usize))) as u32);
    let mut filler: u8 = ((if (unsafe { XMP_Is_Negative_4(from, precision) }) {
        255
    } else {
        0
    }) as u8);
    let mut index: i32 = 0_i32;
    index = 0;
    'loop_: while ((index) < (((tobytes).wrapping_sub(frombytes)) as i32)) {
        'for_body: {
            (*to.postfix_inc()) = filler;
        }
        index.postfix_inc();
    }
    let mut fptr: *const u8 = (from as *const u8).offset(
        (if ((tobytes) < (frombytes)) {
            (tobytes)
        } else {
            (frombytes)
        }) as isize,
    );
    index = 0;
    'loop_: while ((index)
        < ((if ((tobytes) < (frombytes)) {
            (tobytes)
        } else {
            (frombytes)
        }) as i32))
    {
        'for_body: {
            (*to.postfix_inc()) = ((fptr.prefix_dec_deref()));
        }
        index.postfix_inc();
    }
    return (tobytes);
}
pub unsafe fn XMP_Encode_27(mut to: *mut u8, mut from: *const u32, mut precision: i32) -> u32 {
    assert!(!((to).is_null()));
    assert!(!((from).is_null()));
    assert!(((precision) > (0)));
    let mut is_negative: bool = (unsafe { XMP_Is_Negative_4(from, precision) });
    let mut filler: u8 = ((if is_negative { 255 } else { 0 }) as u8);
    let mut number_ptr: *mut u8 = std::ptr::null_mut();
    let end: *mut u8 = (from as *mut u8);
    number_ptr = end.offset((precision) as isize).offset(-((1) as isize));
    'loop_: while ((number_ptr) > (end)) {
        'for_body: {
            if (((*number_ptr) as i32) != (filler as i32)) {
                break 'loop_;
            }
        }
        number_ptr.postfix_dec();
    }
    let mut index: u32 = 0_u32;
    if (((((*number_ptr) as i32) & (128)) != 0) && (!(is_negative)))
        || ((!((((*number_ptr) as i32) & (128)) != 0)) && (is_negative))
    {
        (*to.offset((index.postfix_inc()) as isize)) = filler;
    }
    (*to.offset((index.postfix_inc()) as isize)) = (*number_ptr);
    'loop_: while ((number_ptr) != (end)) {
        (*to.offset((index.postfix_inc()) as isize)) = ((number_ptr.prefix_dec_deref()));
    }
    return (index);
}
pub unsafe fn XMP_Signed_Decode_28(
    mut result: *mut u32,
    mut from: *const u8,
    mut frombytes: i32,
    mut precision: i32,
) {
    assert!(!((result).is_null()));
    assert!(!((from).is_null()));
    assert!(((frombytes) > (0)));
    assert!(((precision) > (0)));
    let mut filler: u8 = ((if ((((*from) as i32) & (128)) != 0) {
        255
    } else {
        0
    }) as u8);
    let mut fillcount: i32 = ((((precision as usize)
        .wrapping_mul((::std::mem::size_of::<u32>() as usize)))
    .wrapping_sub((frombytes as usize))) as i32);
    let mut dest: *mut u8 =
        ((&mut (*result.offset((precision) as isize)) as *mut u32) as *mut u32 as *mut u8);
    let mut index: i32 = 0_i32;
    index = 0;
    'loop_: while ((index) < (fillcount)) {
        'for_body: {
            *(dest.prefix_dec()) = filler;
        }
        index.postfix_inc();
    }
    index = 0;
    'loop_: while ((index) < (frombytes)) {
        'for_body: {
            *(dest.prefix_dec()) = (*from.postfix_inc());
        }
        index.postfix_inc();
    }
}
pub unsafe fn XMP_Unsigned_Decode_30(
    mut result: *mut u32,
    mut from: *const u8,
    mut frombytes: i32,
    mut precision: i32,
) {
    assert!(!((result).is_null()));
    assert!(!((from).is_null()));
    assert!(((frombytes) > (0)));
    assert!(((precision) > (0)));
    let mut fillcount: i32 = ((((precision as usize)
        .wrapping_mul((::std::mem::size_of::<u32>() as usize)))
    .wrapping_sub((frombytes as usize))) as i32);
    let mut dest: *mut u8 =
        ((&mut (*result.offset((precision) as isize)) as *mut u32) as *mut u32 as *mut u8);
    let mut index: i32 = 0_i32;
    index = 0;
    'loop_: while ((index) < (fillcount)) {
        'for_body: {
            *(dest.prefix_dec()) = (('\0' as c_char) as u8);
        }
        index.postfix_inc();
    }
    index = 0;
    'loop_: while ((index) < (frombytes)) {
        'for_body: {
            *(dest.prefix_dec()) = (*from.postfix_inc());
        }
        index.postfix_inc();
    }
}
pub unsafe fn XMP_Significance_6(mut number: *const u32, mut precision: i32) -> i32 {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    number = (number).wrapping_add(precision as usize);
    let mut __do_while = true;
    'loop_: while __do_while || (((precision.prefix_dec_deref())) != 0) {
        __do_while = false;
        if (((number.prefix_dec_deref())) != 0) {
            break;
        }
    }
    return (precision);
}
pub unsafe fn XMP_Inc_31(mut number: *mut u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    let mut __do_while = true;
    'loop_: while __do_while || (((precision.prefix_dec_deref())) != 0) {
        __do_while = false;
        (*number) = (*number).wrapping_add(1_u32);
        if ((*number) != 0) {
            break;
        }
        number.postfix_inc();
    }
}
pub unsafe fn XMP_Dec_32(mut number: *mut u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    let mut __do_while = true;
    'loop_: while __do_while || (((precision.prefix_dec_deref())) != 0) {
        __do_while = false;
        (*number) = (*number).wrapping_sub(1_u32);
        if ((*number) != (!0_u32)) {
            break;
        }
        number.postfix_inc();
    }
}
pub unsafe fn XMP_Neg_33(mut number: *mut u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    (unsafe { XMP_Not_34(number, precision) });
    (unsafe { XMP_Inc_31(number, precision) });
}
pub unsafe fn XMP_Abs_35(mut number: *mut u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    if (unsafe { XMP_Is_Negative_4((number).cast_const(), precision) }) {
        (unsafe { XMP_Neg_33(number, precision) });
    }
}
pub unsafe fn XMP_Shift_Right_Bits_36(mut number: *mut u32, mut bits: i32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((bits) >= (0)));
    assert!(((precision) > (0)));
    if ((bits) == (0)) {
        return;
    }
    if ((bits) == (32)) {
        number = (number).wrapping_add(precision as usize);
        let mut carry: u32 = 0_u32;
        'loop_: while (precision.postfix_dec() != 0) {
            number.postfix_dec();
            let mut temp: u32 = (*number);
            (*number) = carry;
            carry = temp;
        }
        return;
    }
    if ((bits) < (32)) {
        number = (number).wrapping_add(precision as usize);
        let mut carry: u32 = 0_u32;
        let mut bitmask: u32 = ((((1_i64) << (bits)) - (1_i64)) as u32);
        let mut unbits: i32 = ((32) - (bits));
        'loop_: while (precision.postfix_dec() != 0) {
            number.postfix_dec();
            let mut temp: u32 = ((*number) & (bitmask));
            (*number) >>= bits;
            (*number) |= ((carry) << (unbits));
            carry = temp;
        }
        return;
    }
    let mut digits_to_shift: i32 = ((bits) / (32));
    let mut bits_to_shift: i32 = ((bits) % (32));
    let mut index: i32 = 0_i32;
    index = digits_to_shift;
    'loop_: while ((index) < ((precision) - (1))) {
        'for_body: {
            (*number) = (((*(number.offset((digits_to_shift) as isize))) >> (bits_to_shift))
                | ((*(number.offset(((digits_to_shift) + (1)) as isize)))
                    << ((32) - (bits_to_shift))));
            number.postfix_inc();
        }
        index.postfix_inc();
    }
    if ((digits_to_shift) < (precision)) {
        (*number) = ((*(number.offset((digits_to_shift) as isize))) >> (bits_to_shift));
        number.postfix_inc();
    }
    index = 0;
    'loop_: while ((index)
        < (if ((digits_to_shift) < (precision)) {
            (digits_to_shift)
        } else {
            (precision)
        }))
    {
        'for_body: {
            (*number.postfix_inc()) = 0_u32;
        }
        index.postfix_inc();
    }
}
pub unsafe fn XMP_Shift_Left_Bits_37(mut number: *mut u32, mut bits: i32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((bits) >= (0)));
    assert!(((precision) > (0)));
    if ((bits) == (0)) {
        return;
    }
    if ((bits) == (32)) {
        let mut carry: u32 = 0_u32;
        'loop_: while (precision.postfix_dec() != 0) {
            let mut temp: u32 = (*number);
            (*number) = carry;
            carry = temp;
            number.postfix_inc();
        }
        return;
    }
    if ((bits) < (32)) {
        let mut carry: u32 = 0_u32;
        let mut bitmask: u32 = !((-1_i32 as u32) >> (bits));
        let mut unbits: i32 = ((32) - (bits));
        'loop_: while (precision.postfix_dec() != 0) {
            let mut temp: u32 = ((*number) & (bitmask));
            (*number) = (((*number) << (bits)) | ((carry) >> (unbits)));
            carry = temp;
            number.postfix_inc();
        }
        return;
    }
    let mut digits_to_shift: i32 = ((bits) / (32));
    let mut bits_to_shift: i32 = ((bits) % (32));
    let mut index: i32 = 0_i32;
    number = (number).wrapping_add(((precision) - (1)) as usize);
    index = digits_to_shift;
    'loop_: while ((index) < ((precision) - (1))) {
        'for_body: {
            (*number) = (((*(number.offset(-((digits_to_shift) as isize)))) << (bits_to_shift))
                | ((*(number.offset(-(((digits_to_shift) + (1)) as isize))))
                    >> ((32) - (bits_to_shift))));
            number.postfix_dec();
        }
        index.postfix_inc();
    }
    if ((digits_to_shift) < (precision)) {
        (*number) = ((*(number.offset(-((digits_to_shift) as isize)))) << (bits_to_shift));
        number.postfix_dec();
    }
    index = 0;
    'loop_: while ((index)
        < (if ((digits_to_shift) < (precision)) {
            (digits_to_shift)
        } else {
            (precision)
        }))
    {
        'for_body: {
            (*number.postfix_dec()) = 0_u32;
        }
        index.postfix_inc();
    }
}
pub unsafe fn XMP_Rotate_Left_38(
    mut number: *mut u32,
    mut carry: bool,
    mut precision: i32,
) -> bool {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    'loop_: while (precision.postfix_dec() != 0) {
        let mut temp: bool = ((((*number) as i64) & (2147483648_i64)) != (0_i64));
        (*number) = ((*number) << (1));
        if carry {
            (*number) = (*number).wrapping_add(1_u32);
        }
        carry = temp;
        number.postfix_inc();
    }
    return carry;
}
pub unsafe fn XMP_Not_34(mut number: *mut u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    {
        let mut index: i32 = 0;
        'loop_: while ((index) < (precision)) {
            'for_body: {
                (*number) = !(*number);
                number.postfix_inc();
            }
            index.postfix_inc();
        }
    }
}
pub unsafe fn XMP_Init_13(mut number: *mut u32, mut value: u32, mut precision: i32) {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    {
        let mut __tmp_3 = { (number as *mut c_void) };
        let mut byte_0 = __tmp_3 as *mut u8;
        for offset in 0..(precision as usize).wrapping_mul((::std::mem::size_of::<u32>() as usize))
        {
            *byte_0.offset(offset as isize) = (('\0' as c_char) as i32) as u8;
        }
        __tmp_3
    };
    (*number) = value;
}
pub unsafe fn XMP_Count_Bits_21(mut number: *const u32, mut precision: i32) -> u32 {
    assert!(!((number).is_null()));
    assert!(((precision) > (0)));
    let mut sub_precision: i32 = (unsafe { XMP_Significance_6(number, precision) });
    if !(sub_precision != 0) {
        return ((0) as u32);
    }
    let mut total_bit_count: i32 = (unsafe { XMP_Digits_To_Bits_1(sub_precision) });
    number = (number).wrapping_add(((sub_precision) - (1)) as usize);
    let mut high_bit_mask: u32 = 2147483648_u32;
    'loop_: while !(((*number) & (high_bit_mask)) != 0) {
        high_bit_mask >>= 1;
        total_bit_count.postfix_dec();
    }
    return ((total_bit_count) as u32);
}
pub unsafe fn XMP_Count_Bytes_39(mut number: *const u32, mut precision: i32) -> i32 {
    let mut ptr: *mut u8 = (number as *mut u8);
    let mut count: i32 = 0;
    {
        let mut index: u32 = 0_u32;
        'loop_: while ((index as usize)
            < ((precision as usize).wrapping_mul((::std::mem::size_of::<u32>() as usize))))
        {
            'for_body: {
                if !((*ptr) != 0) {
                    break 'loop_;
                }
                count.postfix_inc();
                ptr.postfix_inc();
            }
            index.postfix_inc();
        }
    }
    return (count);
}
pub unsafe fn XMP_Move_40(mut dest: *mut u32, mut source: *const u32, mut precision: i32) {
    {
        let mut __tmp_4 = { (dest as *mut c_void) };
        let mut __tmp_5 = { (source as *const c_void) };
        let mut __tmp_6 =
            { (precision as usize).wrapping_mul((::std::mem::size_of::<u32>() as usize)) };
        if __tmp_6 != 0 {
            ::std::ptr::copy_nonoverlapping(__tmp_5, __tmp_4, __tmp_6)
        }
        __tmp_4
    };
}
pub unsafe fn XMP_Compare_41(
    mut left_number: *const u32,
    mut right_number: *const u32,
    mut precision: i32,
) -> i32 {
    left_number = (left_number).wrapping_add(((precision) - (1)) as usize);
    right_number = (right_number).wrapping_add(((precision) - (1)) as usize);
    let mut __do_while = true;
    'loop_: while __do_while || (((precision.prefix_dec_deref())) != 0) {
        __do_while = false;
        if ((*left_number) < (*right_number)) {
            return -1_i32;
        }
        if ((*left_number) > (*right_number)) {
            return 1;
        }
        left_number.postfix_dec();
        right_number.postfix_dec();
    }
    return 0;
}
pub unsafe fn XMP_Add_42(
    mut result: *mut u32,
    mut left_number: *const u32,
    mut right_number: *const u32,
    mut carry: bool,
    mut precision: i32,
) -> bool {
    'loop_: while (precision.postfix_dec() != 0) {
        let mut term: u32 = (*left_number).wrapping_add((*right_number));
        let mut final_: u32 = (term).wrapping_add((carry as u32));
        carry = (((term) < (*left_number)) || ((carry) && ((final_) == (0_u32))));
        right_number.postfix_inc();
        left_number.postfix_inc();
        (*result.postfix_inc()) = final_;
    }
    return (carry);
}
pub unsafe fn XMP_Add_Int_43(
    mut result: *mut u32,
    mut left_number: *const u32,
    mut right_number: u32,
    mut carry: bool,
    mut precision: i32,
) -> bool {
    'loop_: while (precision.postfix_dec() != 0) {
        let mut term: u32 = (*left_number).wrapping_add(right_number);
        let mut final_: u32 = (term).wrapping_add((carry as u32));
        carry = (((term) < (*left_number)) || ((carry) && ((final_) == (0_u32))));
        right_number = 0_u32;
        left_number.postfix_inc();
        (*result.postfix_inc()) = final_;
    }
    return (carry);
}
pub unsafe fn XMP_Sub_44(
    mut result: *mut u32,
    mut left_number: *const u32,
    mut right_number: *const u32,
    mut borrow: bool,
    mut precision: i32,
) -> bool {
    let mut left_number_ptr: *const u16 = (left_number as *const u16);
    let mut right_number_ptr: *const u16 = (right_number as *const u16);
    let mut result_ptr: *mut u16 = (result as *mut u16);
    precision *= 2;
    'loop_: while (precision.postfix_dec() != 0) {
        let mut x: u32 = (((*left_number_ptr) as u32).wrapping_sub(((*right_number_ptr) as u32)))
            .wrapping_sub((borrow as u32));
        right_number_ptr.postfix_inc();
        left_number_ptr.postfix_inc();
        (*result_ptr.postfix_inc()) = (x as u16);
        borrow = ((((1_i64) << (16)) & (x as i64)) != (0_i64));
    }
    return (borrow);
}
pub unsafe fn XMP_Sub_Int_45(
    mut result: *mut u32,
    mut left_number: *const u32,
    mut right_number: u16,
    mut borrow: bool,
    mut precision: i32,
) -> bool {
    let mut left_number_ptr: *const u16 = (left_number as *const u16);
    let mut result_ptr: *mut u16 = (result as *mut u16);
    precision *= 2;
    'loop_: while (precision.postfix_dec() != 0) {
        let mut x: u32 = (((*left_number_ptr) as u32).wrapping_sub((right_number as u32)))
            .wrapping_sub((borrow as u32));
        left_number_ptr.postfix_inc();
        (*result_ptr.postfix_inc()) = (x as u16);
        borrow = ((((1_i64) << (16)) & (x as i64)) != (0_i64));
        right_number = 0_u16;
    }
    return (borrow);
}
pub unsafe fn XMP_Unsigned_Mult_46(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: *const u32,
    mut precision: i32,
) -> i32 {
    (unsafe { XMP_Init_13(prod, 0_u32, precision) });
    if (unsafe { XMP_Test_Eq_Int_5(multiplicand, 0, precision) })
        || (unsafe { XMP_Test_Eq_Int_5(multiplier, 0, precision) })
    {
        return 0;
    }
    let mut total_bit_count: i32 = ((unsafe { XMP_Count_Bits_21(multiplier, precision) }) as i32);
    let mut high_bit_mask: u32 = (unsafe { XMP_Bits_To_Mask_3(total_bit_count) });
    let mut sub_precision: i32 = (unsafe { XMP_Bits_To_Digits_2(total_bit_count) });
    if !(sub_precision != 0) {
        return (0);
    }
    multiplier = (multiplier).wrapping_add(sub_precision as usize);
    'loop_: while (total_bit_count.postfix_dec() != 0) {
        (unsafe { XMP_Shift_Left_Bits_37(prod, 1, precision) });
        if (((*(multiplier.offset(-((1) as isize)))) & (high_bit_mask)) != 0) {
            (unsafe {
                let _result: *mut u32 = prod;
                let _left_number: *const u32 = (prod).cast_const();
                XMP_Add_42(_result, _left_number, multiplicand, false, precision)
            });
        }
        high_bit_mask >>= 1;
        if !(high_bit_mask != 0) {
            high_bit_mask = 2147483648_u32;
            multiplier.postfix_dec();
        }
    }
    return 0;
}
pub unsafe fn XMP_Unsigned_Mult_Int_47(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: i16,
    mut precision: i32,
) -> i32 {
    let mut m2: *const u16 = (multiplicand as *const u16);
    let mut pr: *mut u16 = (prod as *mut u16);
    let mut carry: u32 = 0_u32;
    {
        let mut i: i32 = 0;
        'loop_: while ((i) < ((precision) * (2))) {
            'for_body: {
                let mut p: u32 =
                    ((multiplier as u32).wrapping_mul(((*m2) as u32))).wrapping_add(carry);
                (*pr) = (p as u16);
                carry = ((p) >> (16));
                m2.postfix_inc();
                pr.postfix_inc();
            }
            i.prefix_inc();
        }
    }
    return (0);
}
pub unsafe fn XMP_Signed_Mult_Int_48(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: i16,
    mut precision: i32,
) -> i32 {
    if (unsafe { XMP_Is_Negative_4(multiplicand, precision) }) {
        let mut abs_multiplicand: [u32; 64] = [0_u32; 64];
        (unsafe { XMP_Move_40(abs_multiplicand.as_mut_ptr(), multiplicand, precision) });
        (unsafe { XMP_Neg_33(abs_multiplicand.as_mut_ptr(), precision) });
        if ((multiplier as i32) < (0)) {
            multiplier = (-(multiplier as i32) as i16);
            (unsafe {
                XMP_Unsigned_Mult_Int_47(
                    prod,
                    (abs_multiplicand.as_mut_ptr()).cast_const(),
                    multiplier,
                    precision,
                )
            });
        } else {
            (unsafe {
                XMP_Unsigned_Mult_Int_47(
                    prod,
                    (abs_multiplicand.as_mut_ptr()).cast_const(),
                    multiplier,
                    precision,
                )
            });
            (unsafe { XMP_Neg_33(prod, precision) });
        }
    } else {
        if ((multiplier as i32) < (0)) {
            multiplier = (-(multiplier as i32) as i16);
            (unsafe { XMP_Unsigned_Mult_Int_47(prod, multiplicand, multiplier, precision) });
            (unsafe { XMP_Neg_33(prod, precision) });
        } else {
            (unsafe { XMP_Unsigned_Mult_Int_47(prod, multiplicand, multiplier, precision) });
        }
    }
    return (0);
}
pub unsafe fn XMP_Signed_Mult_49(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: *const u32,
    mut precision: i32,
) -> i32 {
    if (unsafe { XMP_Is_Negative_4(multiplicand, precision) }) {
        let mut abs_multiplicand: [u32; 64] = [0_u32; 64];
        (unsafe { XMP_Move_40(abs_multiplicand.as_mut_ptr(), multiplicand, precision) });
        (unsafe { XMP_Neg_33(abs_multiplicand.as_mut_ptr(), precision) });
        if (unsafe { XMP_Is_Negative_4(multiplier, precision) }) {
            let mut abs_multiplier: [u32; 64] = [0_u32; 64];
            (unsafe { XMP_Move_40(abs_multiplier.as_mut_ptr(), multiplier, precision) });
            (unsafe { XMP_Neg_33(abs_multiplier.as_mut_ptr(), precision) });
            (unsafe {
                XMP_Unsigned_Mult_46(
                    prod,
                    (abs_multiplicand.as_mut_ptr()).cast_const(),
                    (abs_multiplier.as_mut_ptr()).cast_const(),
                    precision,
                )
            });
        } else {
            (unsafe {
                XMP_Unsigned_Mult_46(
                    prod,
                    (abs_multiplicand.as_mut_ptr()).cast_const(),
                    multiplier,
                    precision,
                )
            });
            (unsafe { XMP_Neg_33(prod, precision) });
        }
    } else {
        if (unsafe { XMP_Is_Negative_4(multiplier, precision) }) {
            let mut abs_multiplier: [u32; 64] = [0_u32; 64];
            (unsafe { XMP_Move_40(abs_multiplier.as_mut_ptr(), multiplier, precision) });
            (unsafe { XMP_Neg_33(abs_multiplier.as_mut_ptr(), precision) });
            (unsafe {
                XMP_Unsigned_Mult_46(
                    prod,
                    multiplicand,
                    (abs_multiplier.as_mut_ptr()).cast_const(),
                    precision,
                )
            });
            (unsafe { XMP_Neg_33(prod, precision) });
        } else {
            (unsafe { XMP_Unsigned_Mult_46(prod, multiplicand, multiplier, precision) });
        }
    }
    return (0);
}
pub unsafe fn XMP_Unsigned_Div_Int_50(
    mut quotient: *mut u32,
    mut dividend: *const u32,
    mut divisor: u16,
    mut precision: i32,
) -> u16 {
    if !(divisor != 0) {
        return 0_u16;
    }
    let mut remainder: u16 = 0_u16;
    (unsafe { XMP_Init_13(quotient, 0_u32, precision) });
    let mut total_bit_count: i32 = ((unsafe { XMP_Count_Bits_21(dividend, precision) }) as i32);
    let mut digit_precision: i32 = (unsafe { XMP_Bits_To_Digits_2(total_bit_count) });
    let mut dividend_ptr: *const u32 = dividend.offset(((digit_precision) - (1)) as isize);
    if !(digit_precision != 0) {
        return ((0) as u16);
    }
    let mut high_bit_mask: u32 = (unsafe { XMP_Bits_To_Mask_3(total_bit_count) });
    let mut quotient_ptr: *mut u32 = quotient.offset(((digit_precision) - (1)) as isize);
    'loop_: while (total_bit_count.postfix_dec() != 0) {
        remainder = ((remainder as i32) << 1) as u16;
        if (((*dividend_ptr) & (high_bit_mask)) != 0) {
            remainder.postfix_inc();
        }
        if ((remainder as i32) >= (divisor as i32)) {
            remainder = ((remainder as i32) - (divisor as i32)) as u16;
            (*quotient_ptr) |= high_bit_mask;
        }
        high_bit_mask >>= 1;
        if !(high_bit_mask != 0) {
            high_bit_mask = 2147483648_u32;
            dividend_ptr.prefix_dec();
            quotient_ptr.prefix_dec();
        }
    }
    return (remainder);
}
pub unsafe fn XMP_Unsigned_Div_51(
    mut remainder: *mut u32,
    mut quotient: *mut u32,
    mut dividend: *const u32,
    mut divisor: *const u32,
    mut precision: i32,
) -> i32 {
    if (unsafe { XMP_Test_Eq_Int_5(divisor, 0, precision) }) {
        return (-1_i32);
    }
    (unsafe { XMP_Init_13(remainder, 0_u32, precision) });
    (unsafe { XMP_Init_13(quotient, 0_u32, precision) });
    let mut total_bit_count: i32 = ((unsafe { XMP_Count_Bits_21(dividend, precision) }) as i32);
    let mut digit_precision: i32 = (unsafe { XMP_Bits_To_Digits_2(total_bit_count) });
    if !(digit_precision != 0) {
        return (0);
    }
    let mut dividend_ptr: *const u32 = dividend.offset(((digit_precision) - (1)) as isize);
    let mut quotient_ptr: *mut u32 = quotient.offset(((digit_precision) - (1)) as isize);
    let mut high_bit_mask: u32 = (unsafe { XMP_Bits_To_Mask_3(total_bit_count) });
    'loop_: while (total_bit_count.postfix_dec() != 0) {
        (unsafe { XMP_Shift_Left_Bits_37(remainder, 1, precision) });
        if (((*dividend_ptr) & (high_bit_mask)) != (0_u32)) {
            (unsafe { XMP_Inc_31(remainder, precision) });
        }
        if ((unsafe { XMP_Compare_41((remainder).cast_const(), divisor, precision) }) >= (0)) {
            (unsafe {
                let _result: *mut u32 = remainder;
                let _left_number: *const u32 = (remainder).cast_const();
                XMP_Sub_44(_result, _left_number, divisor, false, precision)
            });
            (*quotient_ptr) |= high_bit_mask;
        }
        high_bit_mask >>= 1;
        if !(high_bit_mask != 0) {
            high_bit_mask = 2147483648_u32;
            dividend_ptr.postfix_dec();
            quotient_ptr.postfix_dec();
        }
    }
    return 0;
}
pub unsafe fn XMP_Signed_Div_52(
    mut remainder: *mut u32,
    mut quotient: *mut u32,
    mut dividend: *const u32,
    mut divisor: *const u32,
    mut precision: i32,
) {
    let mut negative: bool = false;
    let mut scratch_dividend: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Move_40(scratch_dividend.as_mut_ptr(), dividend, precision) });
    let mut scratch_divisor: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Move_40(scratch_divisor.as_mut_ptr(), divisor, precision) });
    if (unsafe { XMP_Is_Negative_4((scratch_dividend.as_mut_ptr()).cast_const(), precision) }) {
        (unsafe { XMP_Neg_33(scratch_dividend.as_mut_ptr(), precision) });
        negative = !(negative);
    }
    if (unsafe { XMP_Is_Negative_4((scratch_divisor.as_mut_ptr()).cast_const(), precision) }) {
        (unsafe { XMP_Neg_33(scratch_divisor.as_mut_ptr(), precision) });
        negative = !(negative);
    }
    (unsafe {
        XMP_Unsigned_Div_51(
            remainder,
            quotient,
            (scratch_dividend.as_mut_ptr()).cast_const(),
            (scratch_divisor.as_mut_ptr()).cast_const(),
            precision,
        )
    });
    if negative {
        (unsafe { XMP_Neg_33(quotient, precision) });
        if !(unsafe { XMP_Test_Eq_Int_5((remainder).cast_const(), 0, precision) }) {
            (unsafe { XMP_Dec_32(quotient, precision) });
            (unsafe { XMP_Neg_33(remainder, precision) });
            (unsafe {
                let _result: *mut u32 = remainder;
                let _left_number: *const u32 = (remainder).cast_const();
                XMP_Add_42(
                    _result,
                    _left_number,
                    (scratch_divisor.as_mut_ptr()).cast_const(),
                    false,
                    precision,
                )
            });
        }
    }
}
pub unsafe fn XMP_Inverse_A_Mod_B_53(
    mut result: *mut u32,
    mut number: *const u32,
    mut modulus: *const u32,
    mut precision: i32,
) {
    let mut g: [[u32; 64]; 3] = [[0_u32; 64]; 3];
    (unsafe { XMP_Move_40(g[(0) as usize].as_mut_ptr(), modulus, precision) });
    (unsafe { XMP_Move_40(g[(1) as usize].as_mut_ptr(), number, precision) });
    let mut v: [[u32; 64]; 3] = [[0_u32; 64]; 3];
    (unsafe { XMP_Init_13(v[(0) as usize].as_mut_ptr(), 0_u32, precision) });
    (unsafe { XMP_Init_13(v[(1) as usize].as_mut_ptr(), 1_u32, precision) });
    let mut y: [u32; 64] = [0_u32; 64];
    let mut i: i32 = 0_i32;
    i = 1;
    'loop_: while !(unsafe {
        XMP_Test_Eq_Int_5(
            (g[((i) % (3)) as usize].as_mut_ptr()).cast_const(),
            0,
            precision,
        )
    }) {
        'for_body: {
            (unsafe {
                let _remainder: *mut u32 = g[(((i) + (1)) % (3)) as usize].as_mut_ptr();
                let _dividend: *const u32 =
                    (g[(((i) - (1)) % (3)) as usize].as_mut_ptr()).cast_const();
                let _divisor: *const u32 = (g[((i) % (3)) as usize].as_mut_ptr()).cast_const();
                XMP_Unsigned_Div_51(_remainder, y.as_mut_ptr(), _dividend, _divisor, precision)
            });
            (unsafe {
                XMP_Unsigned_Mult_46(
                    result,
                    (v[((i) % (3)) as usize].as_mut_ptr()).cast_const(),
                    (y.as_mut_ptr()).cast_const(),
                    precision,
                )
            });
            (unsafe {
                let _result: *mut u32 = v[(((i) + (1)) % (3)) as usize].as_mut_ptr();
                let _left_number: *const u32 =
                    (v[(((i) - (1)) % (3)) as usize].as_mut_ptr()).cast_const();
                XMP_Sub_44(
                    _result,
                    _left_number,
                    (result).cast_const(),
                    false,
                    precision,
                )
            });
        }
        i.postfix_inc();
    }
    if (unsafe {
        XMP_Is_Negative_4(
            (v[(((i) - (1)) % (3)) as usize].as_mut_ptr()).cast_const(),
            precision,
        )
    }) {
        (unsafe {
            let _result: *mut u32 = v[(((i) - (1)) % (3)) as usize].as_mut_ptr();
            let _left_number: *const u32 =
                (v[(((i) - (1)) % (3)) as usize].as_mut_ptr()).cast_const();
            XMP_Add_42(_result, _left_number, modulus, false, precision)
        });
    }
    (unsafe {
        XMP_Move_40(
            result,
            (v[(((i) - (1)) % (3)) as usize].as_mut_ptr()).cast_const(),
            precision,
        )
    });
}
pub unsafe fn XMP_Reciprocal_54(
    mut quotient: *mut u32,
    mut divisor: *const u32,
    mut precision: i32,
) -> i32 {
    let mut remainder: [u32; 64] = [0_u32; 64];
    if (unsafe { XMP_Test_Eq_Int_5(divisor, 0, precision) }) {
        return -1_i32;
    }
    (unsafe { XMP_Init_13(remainder.as_mut_ptr(), 0_u32, precision) });
    (unsafe { XMP_Init_13(quotient, 0_u32, precision) });
    let mut total_bit_count: u32 = (unsafe { XMP_Count_Bits_21(divisor, precision) });
    let mut high_bit_mask: u32 =
        (unsafe { XMP_Bits_To_Mask_3((((total_bit_count).wrapping_add(1_u32)) as i32)) });
    let mut sub_precision: i32 =
        (unsafe { XMP_Bits_To_Digits_2((((total_bit_count).wrapping_add(1_u32)) as i32)) });
    (unsafe {
        XMP_Set_Bit_7(
            remainder.as_mut_ptr(),
            (total_bit_count).wrapping_sub(1_u32),
        )
    });
    quotient = (quotient).wrapping_add(((sub_precision) - (1)) as usize);
    'loop_: while (total_bit_count.postfix_dec() != 0) {
        (unsafe { XMP_Shift_Left_Bits_37(remainder.as_mut_ptr(), 1, precision) });
        if ((unsafe { XMP_Compare_41((remainder.as_mut_ptr()).cast_const(), divisor, precision) })
            >= (0))
        {
            (unsafe {
                let _result: *mut u32 = remainder.as_mut_ptr();
                let _left_number: *const u32 = (remainder.as_mut_ptr()).cast_const();
                XMP_Sub_44(_result, _left_number, divisor, false, precision)
            });
            (*quotient) |= high_bit_mask;
        }
        high_bit_mask >>= 1;
        if !(high_bit_mask != 0) {
            high_bit_mask = 2147483648_u32;
            quotient.postfix_dec();
        }
    }
    (unsafe { XMP_Init_13(remainder.as_mut_ptr(), 0_u32, precision) });
    return 0;
}
pub unsafe fn XMP_Decode_ASCII_55(
    mut str: *const c_char,
    mut mpn: *mut u32,
    mut precision: i32,
) {
    (unsafe { XMP_Init_13(mpn, 0_u32, precision) });
    if !(!(str).is_null()) {
        return;
    }
    let mut i: i32 = ((cnc_strlen(str)) as i32);
    if ((i) == (0)) {
        return;
    }
    let mut radix: u16 = 0_u16;
    'switch: {
        match {
            {
                let mut __tmp_7 = { ((*str.offset(((i) - (1)) as isize)) as i32) };
                if (0..=255).contains(&__tmp_7) {
                    (__tmp_7 as u8).to_ascii_uppercase() as i32
                } else {
                    __tmp_7
                }
            }
        } {
            __v if __v == (('.' as c_char) as i32) => {
                radix = 10_u16;
                break 'switch;
            }
            __v if __v == (('H' as c_char) as i32) => {
                radix = 16_u16;
                break 'switch;
            }
            __v if __v == (('O' as c_char) as i32) => {
                radix = 8_u16;
                break 'switch;
            }
            __v if __v == (('B' as c_char) as i32) => {
                radix = 2_u16;
                break 'switch;
            }
            _ => {
                radix = 10_u16;
                break 'switch;
            }
        }
    };
    let mut minus: bool = (((*str) as i32) == (('-' as c_char) as i32));
    if minus {
        str.postfix_inc();
    }
    let mut c: u32 = 0_u32;
    'loop_: while (({
        c = (((*str.postfix_inc()) as u8) as u32);
        c
    }) != (0_u32))
    {
        if ((c) == ((',' as c_char) as u32)) {
            continue 'loop_;
        }
        if !((unsafe { cnc_isxdigit(((c as c_char) as i32)) }) != 0) {
            break;
        }
        if ((unsafe { cnc_isdigit(((c as c_char) as i32)) }) != 0) {
            c = (c).wrapping_sub((('0' as c_char) as u32));
        } else {
            c = (((((({
                let mut __tmp_8 = { ((c as c_char) as i32) };
                if (0..=255).contains(&__tmp_8) {
                    (__tmp_8 as u8).to_ascii_uppercase() as i32
                } else {
                    __tmp_8
                }
            }) - (('A' as c_char) as i32)) as u8) as i32)
                + (10)) as u32);
        }
        if ((c) >= (radix as u32)) {
            break;
        }
        (unsafe {
            let _prod: *mut u32 = mpn;
            let _multiplicand: *const u32 = (mpn).cast_const();
            XMP_Unsigned_Mult_Int_47(_prod, _multiplicand, (radix as i16), precision)
        });
        (unsafe {
            let _result: *mut u32 = mpn;
            let _left_number: *const u32 = (mpn).cast_const();
            XMP_Add_Int_43(_result, _left_number, c, false, precision)
        });
    }
    if minus {
        (unsafe { XMP_Neg_33(mpn, precision) });
    }
}
pub unsafe fn XMP_Hybrid_Mul_58(
    mut prod: *mut u16,
    mut multiplicand: *mut u16,
    mut multiplier: u16,
    mut precision: i32,
) {
    let mut carry: u32 = 0_u32;
    {
        let mut i: i32 = 0;
        'loop_: while ((i) < (precision)) {
            'for_body: {
                let mut p: u32 =
                    (multiplier as u32).wrapping_mul(((*multiplicand.postfix_inc()) as u32));
                p = (p).wrapping_add(((*prod) as u32).wrapping_add(carry));
                (*prod.postfix_inc()) = (p as u16);
                carry = ((p) >> (16));
            }
            i.prefix_inc();
        }
    }
    (*prod) = (((*prod) as i32) + ((carry as u16) as i32)) as u16;
}
pub unsafe fn XMP_Double_Mul_59(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: *const u32,
    mut precision: i32,
) {
    (unsafe { XMP_Init_13(prod, 0_u32, ((precision) * (2))) });
    let mut multiplier_ptr: *const u16 = (multiplier as *const u16);
    let mut product_ptr: *mut u16 = (prod as *mut u16);
    {
        let mut i: i32 = 0;
        'loop_: while ((i) < ((precision) * (2))) {
            'for_body: {
                (unsafe {
                    XMP_Hybrid_Mul_58(
                        product_ptr.postfix_inc(),
                        (multiplicand as *mut u16),
                        (*multiplier_ptr.postfix_inc()),
                        ((precision) * (2)),
                    )
                });
            }
            i.prefix_inc();
        }
    }
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _modulus_shift_60_SyncCell<T>(T);
impl<T> std::ops::Deref for _modulus_shift_60_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _modulus_shift_60_SyncCell<T> {}
unsafe impl<T> Send for _modulus_shift_60_SyncCell<T> {}

unsafe fn __static_init__modulus_shift_60() -> _modulus_shift_60_SyncCell<i32> {
    _modulus_shift_60_SyncCell(unsafe {  0_i32 
    })
}

/// The static, initialised exactly once.
pub static _modulus_shift_60: std::sync::OnceLock<_modulus_shift_60_SyncCell<i32>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _modulus_shift_60_get() -> &'static i32 {
    &_modulus_shift_60.get_or_init(|| unsafe { __static_init__modulus_shift_60() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _modulus_shift_60_get_mut() -> &'static mut i32 {
    let cell = _modulus_shift_60.get_or_init(|| unsafe { __static_init__modulus_shift_60() });
    &mut (*(cell as *const _modulus_shift_60_SyncCell<i32> as *mut _modulus_shift_60_SyncCell<i32>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _reciprical_high_digit_61_SyncCell<T>(T);
impl<T> std::ops::Deref for _reciprical_high_digit_61_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _reciprical_high_digit_61_SyncCell<T> {}
unsafe impl<T> Send for _reciprical_high_digit_61_SyncCell<T> {}

unsafe fn __static_init__reciprical_high_digit_61() -> _reciprical_high_digit_61_SyncCell<u16> {
    _reciprical_high_digit_61_SyncCell(unsafe {  0_u16 
    })
}

/// The static, initialised exactly once.
pub static _reciprical_high_digit_61: std::sync::OnceLock<_reciprical_high_digit_61_SyncCell<u16>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _reciprical_high_digit_61_get() -> &'static u16 {
    &_reciprical_high_digit_61.get_or_init(|| unsafe { __static_init__reciprical_high_digit_61() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _reciprical_high_digit_61_get_mut() -> &'static mut u16 {
    let cell = _reciprical_high_digit_61.get_or_init(|| unsafe { __static_init__reciprical_high_digit_61() });
    &mut (*(cell as *const _reciprical_high_digit_61_SyncCell<u16> as *mut _reciprical_high_digit_61_SyncCell<u16>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _reciprical_low_digit_62_SyncCell<T>(T);
impl<T> std::ops::Deref for _reciprical_low_digit_62_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _reciprical_low_digit_62_SyncCell<T> {}
unsafe impl<T> Send for _reciprical_low_digit_62_SyncCell<T> {}

unsafe fn __static_init__reciprical_low_digit_62() -> _reciprical_low_digit_62_SyncCell<u16> {
    _reciprical_low_digit_62_SyncCell(unsafe {  0_u16 
    })
}

/// The static, initialised exactly once.
pub static _reciprical_low_digit_62: std::sync::OnceLock<_reciprical_low_digit_62_SyncCell<u16>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _reciprical_low_digit_62_get() -> &'static u16 {
    &_reciprical_low_digit_62.get_or_init(|| unsafe { __static_init__reciprical_low_digit_62() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _reciprical_low_digit_62_get_mut() -> &'static mut u16 {
    let cell = _reciprical_low_digit_62.get_or_init(|| unsafe { __static_init__reciprical_low_digit_62() });
    &mut (*(cell as *const _reciprical_low_digit_62_SyncCell<u16> as *mut _reciprical_low_digit_62_SyncCell<u16>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _modulus_sub_precision_63_SyncCell<T>(T);
impl<T> std::ops::Deref for _modulus_sub_precision_63_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _modulus_sub_precision_63_SyncCell<T> {}
unsafe impl<T> Send for _modulus_sub_precision_63_SyncCell<T> {}

unsafe fn __static_init__modulus_sub_precision_63() -> _modulus_sub_precision_63_SyncCell<i32> {
    _modulus_sub_precision_63_SyncCell(unsafe {  0_i32 
    })
}

/// The static, initialised exactly once.
pub static _modulus_sub_precision_63: std::sync::OnceLock<_modulus_sub_precision_63_SyncCell<i32>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _modulus_sub_precision_63_get() -> &'static i32 {
    &_modulus_sub_precision_63.get_or_init(|| unsafe { __static_init__modulus_sub_precision_63() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _modulus_sub_precision_63_get_mut() -> &'static mut i32 {
    let cell = _modulus_sub_precision_63.get_or_init(|| unsafe { __static_init__modulus_sub_precision_63() });
    &mut (*(cell as *const _modulus_sub_precision_63_SyncCell<i32> as *mut _modulus_sub_precision_63_SyncCell<i32>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _modulus_bit_count_64_SyncCell<T>(T);
impl<T> std::ops::Deref for _modulus_bit_count_64_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _modulus_bit_count_64_SyncCell<T> {}
unsafe impl<T> Send for _modulus_bit_count_64_SyncCell<T> {}

unsafe fn __static_init__modulus_bit_count_64() -> _modulus_bit_count_64_SyncCell<i32> {
    _modulus_bit_count_64_SyncCell(unsafe {  0_i32 
    })
}

/// The static, initialised exactly once.
pub static _modulus_bit_count_64: std::sync::OnceLock<_modulus_bit_count_64_SyncCell<i32>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _modulus_bit_count_64_get() -> &'static i32 {
    &_modulus_bit_count_64.get_or_init(|| unsafe { __static_init__modulus_bit_count_64() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _modulus_bit_count_64_get_mut() -> &'static mut i32 {
    let cell = _modulus_bit_count_64.get_or_init(|| unsafe { __static_init__modulus_bit_count_64() });
    &mut (*(cell as *const _modulus_bit_count_64_SyncCell<i32> as *mut _modulus_bit_count_64_SyncCell<i32>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _scratch_modulus_65_SyncCell<T>(T);
impl<T> std::ops::Deref for _scratch_modulus_65_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _scratch_modulus_65_SyncCell<T> {}
unsafe impl<T> Send for _scratch_modulus_65_SyncCell<T> {}

unsafe fn __static_init__scratch_modulus_65() -> _scratch_modulus_65_SyncCell<[u32; 64]> {
    _scratch_modulus_65_SyncCell(unsafe {  [0_u32; 64] 
    })
}

/// The static, initialised exactly once.
pub static _scratch_modulus_65: std::sync::OnceLock<_scratch_modulus_65_SyncCell<[u32; 64]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _scratch_modulus_65_get() -> &'static [u32; 64] {
    &_scratch_modulus_65.get_or_init(|| unsafe { __static_init__scratch_modulus_65() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _scratch_modulus_65_get_mut() -> &'static mut [u32; 64] {
    let cell = _scratch_modulus_65.get_or_init(|| unsafe { __static_init__scratch_modulus_65() });
    &mut (*(cell as *const _scratch_modulus_65_SyncCell<[u32; 64]> as *mut _scratch_modulus_65_SyncCell<[u32; 64]>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _double_staging_number_66_SyncCell<T>(T);
impl<T> std::ops::Deref for _double_staging_number_66_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _double_staging_number_66_SyncCell<T> {}
unsafe impl<T> Send for _double_staging_number_66_SyncCell<T> {}

unsafe fn __static_init__double_staging_number_66() -> _double_staging_number_66_SyncCell<[u32; 130]> {
    _double_staging_number_66_SyncCell(unsafe {  [0_u32; 130] 
    })
}

/// The static, initialised exactly once.
pub static _double_staging_number_66: std::sync::OnceLock<_double_staging_number_66_SyncCell<[u32; 130]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _double_staging_number_66_get() -> &'static [u32; 130] {
    &_double_staging_number_66.get_or_init(|| unsafe { __static_init__double_staging_number_66() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _double_staging_number_66_get_mut() -> &'static mut [u32; 130] {
    let cell = _double_staging_number_66.get_or_init(|| unsafe { __static_init__double_staging_number_66() });
    &mut (*(cell as *const _double_staging_number_66_SyncCell<[u32; 130]> as *mut _double_staging_number_66_SyncCell<[u32; 130]>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _mod_quotient_67_SyncCell<T>(T);
impl<T> std::ops::Deref for _mod_quotient_67_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _mod_quotient_67_SyncCell<T> {}
unsafe impl<T> Send for _mod_quotient_67_SyncCell<T> {}

unsafe fn __static_init__mod_quotient_67() -> _mod_quotient_67_SyncCell<[u32; 4]> {
    _mod_quotient_67_SyncCell(unsafe {  [0_u32; 4] 
    })
}

/// The static, initialised exactly once.
pub static _mod_quotient_67: std::sync::OnceLock<_mod_quotient_67_SyncCell<[u32; 4]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _mod_quotient_67_get() -> &'static [u32; 4] {
    &_mod_quotient_67.get_or_init(|| unsafe { __static_init__mod_quotient_67() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _mod_quotient_67_get_mut() -> &'static mut [u32; 4] {
    let cell = _mod_quotient_67.get_or_init(|| unsafe { __static_init__mod_quotient_67() });
    &mut (*(cell as *const _mod_quotient_67_SyncCell<[u32; 4]> as *mut _mod_quotient_67_SyncCell<[u32; 4]>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct _mod_divisor_68_SyncCell<T>(T);
impl<T> std::ops::Deref for _mod_divisor_68_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for _mod_divisor_68_SyncCell<T> {}
unsafe impl<T> Send for _mod_divisor_68_SyncCell<T> {}

unsafe fn __static_init__mod_divisor_68() -> _mod_divisor_68_SyncCell<[u32; 4]> {
    _mod_divisor_68_SyncCell(unsafe {  [0_u32; 4] 
    })
}

/// The static, initialised exactly once.
pub static _mod_divisor_68: std::sync::OnceLock<_mod_divisor_68_SyncCell<[u32; 4]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn _mod_divisor_68_get() -> &'static [u32; 4] {
    &_mod_divisor_68.get_or_init(|| unsafe { __static_init__mod_divisor_68() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn _mod_divisor_68_get_mut() -> &'static mut [u32; 4] {
    let cell = _mod_divisor_68.get_or_init(|| unsafe { __static_init__mod_divisor_68() });
    &mut (*(cell as *const _mod_divisor_68_SyncCell<[u32; 4]> as *mut _mod_divisor_68_SyncCell<[u32; 4]>)).0
}
pub unsafe fn XMP_Prepare_Modulus_69(mut n_modulus: *const u32, mut precision: i32) -> i32 {
    (unsafe {
        XMP_Move_40(
            (*_scratch_modulus_65_get_mut()).as_mut_ptr(),
            n_modulus,
            precision,
        )
    });
    (*_modulus_bit_count_64_get_mut()) = ((unsafe {
        XMP_Count_Bits_21(
            ((*_scratch_modulus_65_get_mut()).as_mut_ptr())
                .cast_const(),
            precision,
        )
    }) as i32);
    (*_modulus_sub_precision_63_get_mut()) =
        ((((*_modulus_bit_count_64_get_mut()) + (16)) - (1))
            / (16));
    let mut sub_precision: i32 = (unsafe {
        XMP_Significance_6(
            ((*_scratch_modulus_65_get_mut()).as_mut_ptr())
                .cast_const(),
            precision,
        )
    });
    (unsafe {
        XMP_Move_40(
            (*_mod_divisor_68_get_mut()).as_mut_ptr(),
            (&mut (*_scratch_modulus_65_get_mut())
                [((sub_precision) - (2)) as usize] as *mut u32)
                .cast_const(),
            2,
        )
    });
    (*_modulus_shift_60_get_mut()) = (((unsafe {
        XMP_Count_Bits_21(
            ((*_mod_divisor_68_get_mut()).as_mut_ptr())
                .cast_const(),
            2,
        )
    })
    .wrapping_sub((((2) * (16)) as u32)))
        as i32);
    (unsafe {
        XMP_Shift_Right_Bits_36(
            (*_mod_divisor_68_get_mut()).as_mut_ptr(),
            (*_modulus_shift_60_get_mut()),
            2,
        )
    });
    (unsafe {
        XMP_Reciprocal_54(
            (*_mod_quotient_67_get_mut()).as_mut_ptr(),
            ((*_mod_divisor_68_get_mut()).as_mut_ptr())
                .cast_const(),
            2,
        )
    });
    (unsafe {
        XMP_Shift_Right_Bits_36(
            (*_mod_quotient_67_get_mut()).as_mut_ptr(),
            1,
            2,
        )
    });
    (*_modulus_shift_60_get_mut()) =
        ((((*_modulus_shift_60_get_mut()) + ((16) - (1)))
            % (16))
            + (1));
    (unsafe {
        XMP_Inc_31(
            (*_mod_quotient_67_get_mut()).as_mut_ptr(),
            2,
        )
    });
    if ((unsafe {
        XMP_Count_Bits_21(
            ((*_mod_quotient_67_get_mut()).as_mut_ptr())
                .cast_const(),
            2,
        )
    }) > (((2) * (16)) as u32))
    {
        (unsafe {
            XMP_Shift_Right_Bits_36(
                (*_mod_quotient_67_get_mut()).as_mut_ptr(),
                1,
                2,
            )
        });
        (*_modulus_shift_60_get_mut()).postfix_dec();
    }
    let mut mpm: *mut u16 = ((*_mod_quotient_67_get_mut())
        .as_mut_ptr() as *mut u16);
    (*_reciprical_low_digit_62_get_mut()) =
        (*mpm.postfix_inc());
    (*_reciprical_high_digit_61_get_mut()) = (*mpm);
    return 0;
}
pub unsafe fn XMP_Mod_Mult_70(
    mut prod: *mut u32,
    mut multiplicand: *const u32,
    mut multiplier: *const u32,
    mut precision: i32,
) -> i32 {
    (unsafe {
        XMP_Double_Mul_59(
            (*_double_staging_number_66_get_mut())
                .as_mut_ptr(),
            multiplicand,
            multiplier,
            precision,
        )
    });
    let mut double_precision: i32 = (((precision) * (2)) + (1));
    (*_double_staging_number_66_get_mut())
        [((double_precision) - (1)) as usize] = 0_u32;
    let mut dmi: i32 = ((unsafe {
        XMP_Significance_6(
            ((*_double_staging_number_66_get_mut())
                .as_mut_ptr())
            .cast_const(),
            double_precision,
        )
    }) * (2));
    if ((dmi) >= (*_modulus_sub_precision_63_get_mut())) {
        (unsafe {
            XMP_Inc_31(
                (*_double_staging_number_66_get_mut())
                    .as_mut_ptr(),
                double_precision,
            )
        });
        (unsafe {
            XMP_Neg_33(
                (*_double_staging_number_66_get_mut())
                    .as_mut_ptr(),
                double_precision,
            )
        });
        let mut nqd: i32 = (((dmi) + (1))
            - (*_modulus_sub_precision_63_get_mut()));
        let mut dmph: *mut u16 =
            ((*_double_staging_number_66_get_mut())
                .as_mut_ptr() as *mut u16)
                .offset((dmi) as isize)
                .offset((1) as isize);
        let mut dmpl: *mut u16 = dmph.offset(
            -((*_modulus_sub_precision_63_get_mut()) as isize),
        );
        'loop_: while (nqd != 0) {
            'for_body: {
                dmph.prefix_dec();
                dmpl.prefix_dec();
                let mut q: u16 = (unsafe { mp_quo_digit_71(dmph) });
                if ((q as i32) > (0)) {
                    (unsafe {
                        XMP_Hybrid_Mul_58(
                            dmpl,
                            ((*_scratch_modulus_65_get_mut())
                                .as_mut_ptr() as *mut u16),
                            q,
                            ((precision) * (2)),
                        )
                    });
                    if !((((*dmph) as i32) & (32768)) != 0) {
                        let mut dmp: *mut u16 = dmpl;
                        if (unsafe {
                            let _result: *mut u32 = (dmp as *mut u32);
                            let _left_number: *const u32 = (dmp as *mut u32).cast_const();
                            XMP_Sub_44(
                                _result,
                                _left_number,
                                ((*_scratch_modulus_65_get_mut())
                                .as_mut_ptr())
                                .cast_const(),
                                false,
                                precision,
                            )
                        }) {
                            (*dmph).postfix_dec();
                        }
                    }
                }
            }
            nqd.postfix_dec();
        }
        (unsafe {
            XMP_Neg_33(
                (*_double_staging_number_66_get_mut())
                    .as_mut_ptr(),
                precision,
            )
        });
        (unsafe {
            XMP_Dec_32(
                (*_double_staging_number_66_get_mut())
                    .as_mut_ptr(),
                precision,
            )
        });
    }
    (unsafe {
        XMP_Move_40(
            prod,
            ((*_double_staging_number_66_get_mut())
                .as_mut_ptr())
            .cast_const(),
            precision,
        )
    });
    return (0);
}
pub unsafe fn XMP_Mod_Mult_Clear_72(mut precision: i32) {
    (unsafe {
        XMP_Init_13(
            (*_scratch_modulus_65_get_mut()).as_mut_ptr(),
            0_u32,
            precision,
        )
    });
    (unsafe {
        XMP_Init_13(
            (*_double_staging_number_66_get_mut())
                .as_mut_ptr(),
            0_u32,
            precision,
        )
    });
    (unsafe {
        let _number: *mut u32 =
            (*_mod_quotient_67_get_mut()).as_mut_ptr();
        let _precision: i32 = (((::std::mem::size_of::<[u32; 4]>() as usize)
            .wrapping_div((::std::mem::size_of::<u32>() as usize)))
            as i32);
        XMP_Init_13(_number, 0_u32, _precision)
    });
    (unsafe {
        let _number: *mut u32 =
            (*_mod_divisor_68_get_mut()).as_mut_ptr();
        let _precision: i32 = (((::std::mem::size_of::<[u32; 4]>() as usize)
            .wrapping_div((::std::mem::size_of::<u32>() as usize)))
            as i32);
        XMP_Init_13(_number, 0_u32, _precision)
    });
    (*_modulus_shift_60_get_mut()) = {
        (*_modulus_bit_count_64_get_mut()) = 0;
        (*_modulus_bit_count_64_get_mut())
    };
    (*_reciprical_high_digit_61_get_mut()) = {
        (*_reciprical_low_digit_62_get_mut()) = 0_u16;
        (*_reciprical_low_digit_62_get_mut())
    };
    (*_modulus_sub_precision_63_get_mut()) = 0;
}
pub unsafe fn mp_quo_digit_71(mut dividend: *mut u16) -> u16 {
    let mut q: u32 = 0_u32;
    let mut q0: u32 = 0_u32;
    let mut q1: u32 = 0_u32;
    let mut q2: u32 = 0_u32;
    q1 = (((((*dividend.offset((-2_i32) as isize)) as i32) ^ ((!0 as u16) as i32)) as u32)
        .wrapping_mul(
            ((*_reciprical_high_digit_61_get_mut()) as u32),
        ))
    .wrapping_add(
        ((*_reciprical_high_digit_61_get_mut()) as u32),
    );
    q2 = ((((((((*dividend.offset((-1_i32) as isize)) as i32) ^ ((!0 as u16) as i32)) as u32)
        .wrapping_mul(
            ((*_reciprical_low_digit_62_get_mut()) as u32),
        )) as i64)
        + ((1_i64) << (16))) as u32);
    q0 = (((q1) >> (1)).wrapping_add(((q2) >> (1)))).wrapping_add(1_u32);
    q1 = ((((*dividend.offset((-1_i32) as isize)) as i32) ^ ((!0 as u16) as i32)) as u32)
        .wrapping_mul(
            ((*_reciprical_high_digit_61_get_mut()) as u32),
        );
    q2 = ((((*dividend.offset((0) as isize)) as i32) ^ ((!0 as u16) as i32)) as u32).wrapping_mul(
        ((*_reciprical_low_digit_62_get_mut()) as u32),
    );
    q = ((((q0) >> (16)).wrapping_add(((q1) >> (1)))).wrapping_add(((q2) >> (1))))
        .wrapping_add(1_u32);
    q = ((q) >> ((16) - (2))).wrapping_add(
        ((((((*dividend.offset((0) as isize)) as i32) ^ ((!0 as u16) as i32)) as u32)
            .wrapping_mul(
                ((*_reciprical_high_digit_61_get_mut())
                    as u32),
            ))
            << (1)),
    );
    q >>= (*_modulus_shift_60_get_mut());
    return ((if ((q) < (((((1_i64) << (16)) as u32) as u32).wrapping_sub(1_u32))) {
        (q)
    } else {
        (((((1_i64) << (16)) as u32) as u32).wrapping_sub(1_u32))
    }) as u16);
}
pub unsafe fn xmp_exponent_mod_22(
    mut expout: *mut u32,
    mut expin: *const u32,
    mut exponent_ptr: *const u32,
    mut modulus: *const u32,
    mut precision: i32,
) -> i32 {
    let mut product: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Init_13(expout, 1_u32, precision) });
    if (unsafe { XMP_Test_Eq_Int_5(exponent_ptr, 0, precision) }) {
        if (unsafe { XMP_Test_Eq_Int_5(expin, 0, precision) }) {
            return -1_i32;
        }
        return 0;
    }
    if (unsafe { XMP_Test_Eq_Int_5(modulus, 0, precision) }) {
        return -2_i32;
    }
    if ((unsafe { XMP_Compare_41(expin, modulus, precision) }) >= (0)) {
        return -3_i32;
    }
    if ((unsafe { XMP_Compare_41(exponent_ptr, modulus, precision) }) >= (0)) {
        return -4_i32;
    }
    let mut limited_precision: i32 = (unsafe { XMP_Significance_6(modulus, precision) });
    if ((unsafe { XMP_Prepare_Modulus_69(modulus, limited_precision) }) != 0) {
        return -5_i32;
    }
    let mut total_bit_count: i32 =
        ((unsafe { XMP_Count_Bits_21(exponent_ptr, limited_precision) }) as i32);
    let mut sub_precision: i32 = (unsafe { XMP_Bits_To_Digits_2(total_bit_count) });
    if !(sub_precision != 0) {
        return (0);
    }
    let mut high_bit_mask: u32 = (unsafe { XMP_Bits_To_Mask_3(total_bit_count) });
    exponent_ptr = (exponent_ptr).wrapping_add(((sub_precision) - (1)) as usize);
    total_bit_count.postfix_dec();
    (unsafe { XMP_Move_40(expout, expin, limited_precision) });
    high_bit_mask >>= 1;
    if !(high_bit_mask != 0) {
        high_bit_mask = 2147483648_u32;
        exponent_ptr.postfix_dec();
    }
    'loop_: while (total_bit_count.postfix_dec() != 0) {
        (unsafe {
            let _multiplicand: *const u32 = (expout).cast_const();
            let _multiplier: *const u32 = (expout).cast_const();
            XMP_Mod_Mult_70(
                product.as_mut_ptr(),
                _multiplicand,
                _multiplier,
                limited_precision,
            )
        });
        if (((*exponent_ptr) & (high_bit_mask)) != 0) {
            (unsafe {
                XMP_Mod_Mult_70(
                    expout,
                    (product.as_mut_ptr()).cast_const(),
                    expin,
                    limited_precision,
                )
            });
        } else {
            (unsafe {
                XMP_Move_40(
                    expout,
                    (product.as_mut_ptr()).cast_const(),
                    limited_precision,
                )
            });
        }
        high_bit_mask >>= 1;
        if !(high_bit_mask != 0) {
            high_bit_mask = 2147483648_u32;
            exponent_ptr.postfix_dec();
        }
    }
    (unsafe { XMP_Init_13(product.as_mut_ptr(), 0_u32, limited_precision) });
    (unsafe { XMP_Mod_Mult_Clear_72(limited_precision) });
    return 0;
}
pub unsafe fn memrev_73(mut buffer: *mut c_char, mut length: usize) {
    let mut r2: *mut c_char =
        (&mut (*buffer.offset(((length).wrapping_sub(1_usize)) as isize)) as *mut c_char);
    'loop_: while ((buffer) < (r2)) {
        let mut b: c_char = (*buffer);
        (*buffer.postfix_inc()) = (*r2);
        (*r2.postfix_dec()) = b;
    }
}
pub unsafe fn pfunc_74(mut pkey: *const c_void, mut base: *const c_void) -> i32 {
    if (((*(pkey as *mut u16)) as i32) < ((*(base as *mut u16)) as i32)) {
        return (-1_i32);
    }
    if (((*(pkey as *mut u16)) as i32) > ((*(base as *mut u16)) as i32)) {
        return (1);
    }
    return (0);
}
pub unsafe fn XMP_Is_Small_Prime_75(mut candidate: *const u32, mut precision: i32) -> bool {
    if ((unsafe { XMP_Significance_6(candidate, precision) }) > (1)) {
        return (false);
    }
    if ((*candidate)
        > ((*primeTable_0_get_mut())
            [((((::std::mem::size_of::<[u16; 3511]>() as usize)
                .wrapping_div((::std::mem::size_of::<u16>() as usize))) as usize)
                .wrapping_sub(1_usize))] as u32))
    {
        return false;
    }
    let mut ptr: *mut u32 = ((cnc_bsearch(
        ((&mut candidate as *mut *const u32) as *const c_void),
        ((&mut (*primeTable_0_get_mut())[(0) as usize]
            as *mut u16) as *const c_void),
        ((::std::mem::size_of::<[u16; 3511]>() as usize)
            .wrapping_div((::std::mem::size_of::<u16>() as usize))),
        ::std::mem::size_of::<u16>(),
        Some(std::mem::transmute::<
            *const (),
            unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
        >(
            (pfunc_74 as unsafe fn(*const c_void, *const c_void) -> i32)
                as *const (),
        )),
    )) as *mut u32);
    return (!((ptr).is_null()));
}
pub unsafe fn XMP_Small_Divisors_Test_76(mut candidate: *const u32, mut precision: i32) -> bool {
    let mut quotient: [u32; 64] = [0_u32; 64];
    {
        let mut i: u32 = 0_u32;
        'loop_: while ((i as usize)
            < ((::std::mem::size_of::<[u16; 3511]>() as usize)
                .wrapping_div((::std::mem::size_of::<u16>() as usize))))
        {
            'for_body: {
                if (((unsafe {
                    XMP_Unsigned_Div_Int_50(
                        quotient.as_mut_ptr(),
                        candidate,
                        (*primeTable_0_get_mut())
                            [(i) as usize],
                        precision,
                    )
                }) as i32)
                    == (0))
                {
                    return (false);
                }
            }
            i.postfix_inc();
        }
    }
    return (true);
}
pub unsafe fn XMP_Fermat_Test_77(
    mut candidate_prime: *const u32,
    mut rounds: u32,
    mut precision: i32,
) -> bool {
    assert!(
        ((rounds as usize)
            < ((::std::mem::size_of::<[u16; 3511]>() as usize)
                .wrapping_div((::std::mem::size_of::<u16>() as usize))))
    );
    let mut term: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Move_40(term.as_mut_ptr(), candidate_prime, precision) });
    (unsafe { XMP_Dec_32(term.as_mut_ptr(), precision) });
    {
        let mut i: u32 = 0_u32;
        'loop_: while ((i) < (rounds)) {
            'for_body: {
                let mut result: [u32; 64] = [0_u32; 64];
                let mut small_prime: [u32; 64] = [0_u32; 64];
                (unsafe {
                    XMP_Init_13(
                        small_prime.as_mut_ptr(),
                        ((*primeTable_0_get_mut())
                            [(i) as usize] as u32),
                        precision,
                    )
                });
                (unsafe {
                    xmp_exponent_mod_22(
                        result.as_mut_ptr(),
                        (small_prime.as_mut_ptr()).cast_const(),
                        (term.as_mut_ptr()).cast_const(),
                        candidate_prime,
                        precision,
                    )
                });
                if !(unsafe { XMP_Test_Eq_Int_5((result.as_mut_ptr()).cast_const(), 1, precision) })
                {
                    return (false);
                }
            }
            i.postfix_inc();
        }
    }
    return (true);
}
pub unsafe fn XMP_Rabin_Miller_Test_78(
    rng: *mut Straw,
    mut w: *const u32,
    mut rounds: i32,
    mut precision: i32,
) -> bool {
    let mut wminus1: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Sub_Int_45(wminus1.as_mut_ptr(), w, 1_u16, false, precision) });
    let mut maxbitprecision: u32 = ((((precision as usize)
        .wrapping_mul((::std::mem::size_of::<u32>() as usize)))
    .wrapping_mul(8_usize)) as u32);
    let mut a: u32 = 0_u32;
    a = 0_u32;
    'loop_: while ((a) < (maxbitprecision)) {
        'for_body: {
            if (unsafe { XMP_Test_Bit_8((wminus1.as_mut_ptr()).cast_const(), a) }) {
                break 'loop_;
            }
        }
        a.postfix_inc();
    }
    let mut m: [u32; 64] = [0_u32; 64];
    (unsafe {
        XMP_Move_40(
            m.as_mut_ptr(),
            (wminus1.as_mut_ptr()).cast_const(),
            precision,
        )
    });
    (unsafe { XMP_Shift_Right_Bits_36(wminus1.as_mut_ptr(), (a as i32), precision) });
    {
        let mut i: i32 = 0;
        'loop_: while ((i) < (rounds)) {
            'for_body: {
                let mut b: [u32; 64] = [0_u32; 64];
                let mut temp: [u32; 64] = [0_u32; 64];
                (unsafe { XMP_Init_13(temp.as_mut_ptr(), 2_u32, precision) });
                (unsafe {
                    XMP_Randomize_79(
                        b.as_mut_ptr(),
                        rng,
                        (temp.as_mut_ptr()).cast_const(),
                        (wminus1.as_mut_ptr()).cast_const(),
                        precision,
                    )
                });
                let mut z: [u32; 64] = [0_u32; 64];
                (unsafe {
                    xmp_exponent_mod_22(
                        z.as_mut_ptr(),
                        (b.as_mut_ptr()).cast_const(),
                        (m.as_mut_ptr()).cast_const(),
                        w,
                        precision,
                    )
                });
                if (unsafe { XMP_Test_Eq_Int_5((z.as_mut_ptr()).cast_const(), 1, precision) })
                    || ((unsafe {
                        XMP_Compare_41(
                            (z.as_mut_ptr()).cast_const(),
                            (wminus1.as_mut_ptr()).cast_const(),
                            precision,
                        )
                    }) == (0))
                {
                    break 'for_body;
                }
                let mut j: i32 = 0_i32;
                j = 1;
                'loop__2: while ((j) < (a as i32)) {
                    'for_body_2: {
                        let mut t2: [u32; 64] = [0_u32; 64];
                        (unsafe {
                            xmp_exponent_mod_22(
                                t2.as_mut_ptr(),
                                (z.as_mut_ptr()).cast_const(),
                                (temp.as_mut_ptr()).cast_const(),
                                w,
                                precision,
                            )
                        });
                        if ((unsafe {
                            XMP_Compare_41(
                                (t2.as_mut_ptr()).cast_const(),
                                (wminus1.as_mut_ptr()).cast_const(),
                                precision,
                            )
                        }) == (0))
                        {
                            break 'loop__2;
                        }
                        if (unsafe {
                            XMP_Test_Eq_Int_5((z.as_mut_ptr()).cast_const(), 1, precision)
                        }) {
                            return false;
                        }
                    }
                    j.postfix_inc();
                }
                if ((j as u32) == (a)) {
                    return false;
                }
            }
            i.postfix_inc();
        }
    }
    return true;
}
pub unsafe fn XMP_Randomize_80(
    mut result: *mut u32,
    rng: *mut Straw,
    mut total_bits: i32,
    mut precision: i32,
) {
    assert!(((unsafe { XMP_Bits_To_Digits_2(total_bits,) }) <= ((2048) / (32))));
    total_bits = (if ((total_bits) < ((precision) * (32))) {
        (total_bits)
    } else {
        ((precision) * (32))
    });
    let mut nbytes: u32 = ((((total_bits) / (8)) + (1)) as u32);
    (unsafe { XMP_Init_13(result, 0_u32, precision) });
    (unsafe { (*rng).Get((result as *mut c_void), (nbytes as i32)) });
    (*(result as *mut u8).offset(((nbytes).wrapping_sub(1_u32)) as isize)) =
        (((*(result as *mut u8).offset(((nbytes).wrapping_sub(1_u32)) as isize)) as i32)
            & (((!((!0) << ((total_bits) % (8)))) as u8) as i32)) as u8;
}
pub unsafe fn XMP_Randomize_79(
    mut result: *mut u32,
    rng: *mut Straw,
    mut minval: *const u32,
    mut maxval: *const u32,
    mut precision: i32,
) {
    let mut range: [u32; 64] = [0_u32; 64];
    (unsafe { XMP_Sub_44(range.as_mut_ptr(), maxval, minval, false, precision) });
    let mut bit_count: u32 =
        (unsafe { XMP_Count_Bits_21((range.as_mut_ptr()).cast_const(), precision) });
    let mut __do_while = true;
    'loop_: while __do_while
        || ((unsafe {
            XMP_Compare_41(
                (result).cast_const(),
                (range.as_mut_ptr()).cast_const(),
                precision,
            )
        }) > (0))
    {
        __do_while = false;
        (unsafe { XMP_Randomize_80(result, rng, (bit_count as i32), precision) });
    }
    (unsafe {
        let _result: *mut u32 = result;
        let _left_number: *const u32 = (result).cast_const();
        XMP_Add_42(_result, _left_number, minval, false, precision)
    });
}
pub unsafe fn XMP_Is_Prime_81(mut prime: *const u32, mut precision: i32) -> bool {
    if !(((*prime) & (1_u32)) != 0) {
        return (false);
    }
    if (unsafe { XMP_Is_Small_Prime_75(prime, precision) }) {
        return (true);
    }
    if !(unsafe { XMP_Small_Divisors_Test_76(prime, precision) }) {
        return (false);
    }
    if !(unsafe { XMP_Fermat_Test_77(prime, 2_u32, precision) }) {
        return (false);
    }
    return (true);
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct primeTable_0_SyncCell<T>(T);
impl<T> std::ops::Deref for primeTable_0_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for primeTable_0_SyncCell<T> {}
unsafe impl<T> Send for primeTable_0_SyncCell<T> {}

unsafe fn __static_init_primeTable_0() -> primeTable_0_SyncCell<[u16; 3511]> {
    primeTable_0_SyncCell(unsafe { 
        [
            2_u16, 3_u16, 5_u16, 7_u16, 11_u16, 13_u16, 17_u16, 19_u16, 23_u16, 29_u16, 31_u16,
            37_u16, 41_u16, 43_u16, 47_u16, 53_u16, 59_u16, 61_u16, 67_u16, 71_u16, 73_u16, 79_u16,
            83_u16, 89_u16, 97_u16, 101_u16, 103_u16, 107_u16, 109_u16, 113_u16, 127_u16, 131_u16,
            137_u16, 139_u16, 149_u16, 151_u16, 157_u16, 163_u16, 167_u16, 173_u16, 179_u16,
            181_u16, 191_u16, 193_u16, 197_u16, 199_u16, 211_u16, 223_u16, 227_u16, 229_u16,
            233_u16, 239_u16, 241_u16, 251_u16, 257_u16, 263_u16, 269_u16, 271_u16, 277_u16,
            281_u16, 283_u16, 293_u16, 307_u16, 311_u16, 313_u16, 317_u16, 331_u16, 337_u16,
            347_u16, 349_u16, 353_u16, 359_u16, 367_u16, 373_u16, 379_u16, 383_u16, 389_u16,
            397_u16, 401_u16, 409_u16, 419_u16, 421_u16, 431_u16, 433_u16, 439_u16, 443_u16,
            449_u16, 457_u16, 461_u16, 463_u16, 467_u16, 479_u16, 487_u16, 491_u16, 499_u16,
            503_u16, 509_u16, 521_u16, 523_u16, 541_u16, 547_u16, 557_u16, 563_u16, 569_u16,
            571_u16, 577_u16, 587_u16, 593_u16, 599_u16, 601_u16, 607_u16, 613_u16, 617_u16,
            619_u16, 631_u16, 641_u16, 643_u16, 647_u16, 653_u16, 659_u16, 661_u16, 673_u16,
            677_u16, 683_u16, 691_u16, 701_u16, 709_u16, 719_u16, 727_u16, 733_u16, 739_u16,
            743_u16, 751_u16, 757_u16, 761_u16, 769_u16, 773_u16, 787_u16, 797_u16, 809_u16,
            811_u16, 821_u16, 823_u16, 827_u16, 829_u16, 839_u16, 853_u16, 857_u16, 859_u16,
            863_u16, 877_u16, 881_u16, 883_u16, 887_u16, 907_u16, 911_u16, 919_u16, 929_u16,
            937_u16, 941_u16, 947_u16, 953_u16, 967_u16, 971_u16, 977_u16, 983_u16, 991_u16,
            997_u16, 1009_u16, 1013_u16, 1019_u16, 1021_u16, 1031_u16, 1033_u16, 1039_u16,
            1049_u16, 1051_u16, 1061_u16, 1063_u16, 1069_u16, 1087_u16, 1091_u16, 1093_u16,
            1097_u16, 1103_u16, 1109_u16, 1117_u16, 1123_u16, 1129_u16, 1151_u16, 1153_u16,
            1163_u16, 1171_u16, 1181_u16, 1187_u16, 1193_u16, 1201_u16, 1213_u16, 1217_u16,
            1223_u16, 1229_u16, 1231_u16, 1237_u16, 1249_u16, 1259_u16, 1277_u16, 1279_u16,
            1283_u16, 1289_u16, 1291_u16, 1297_u16, 1301_u16, 1303_u16, 1307_u16, 1319_u16,
            1321_u16, 1327_u16, 1361_u16, 1367_u16, 1373_u16, 1381_u16, 1399_u16, 1409_u16,
            1423_u16, 1427_u16, 1429_u16, 1433_u16, 1439_u16, 1447_u16, 1451_u16, 1453_u16,
            1459_u16, 1471_u16, 1481_u16, 1483_u16, 1487_u16, 1489_u16, 1493_u16, 1499_u16,
            1511_u16, 1523_u16, 1531_u16, 1543_u16, 1549_u16, 1553_u16, 1559_u16, 1567_u16,
            1571_u16, 1579_u16, 1583_u16, 1597_u16, 1601_u16, 1607_u16, 1609_u16, 1613_u16,
            1619_u16, 1621_u16, 1627_u16, 1637_u16, 1657_u16, 1663_u16, 1667_u16, 1669_u16,
            1693_u16, 1697_u16, 1699_u16, 1709_u16, 1721_u16, 1723_u16, 1733_u16, 1741_u16,
            1747_u16, 1753_u16, 1759_u16, 1777_u16, 1783_u16, 1787_u16, 1789_u16, 1801_u16,
            1811_u16, 1823_u16, 1831_u16, 1847_u16, 1861_u16, 1867_u16, 1871_u16, 1873_u16,
            1877_u16, 1879_u16, 1889_u16, 1901_u16, 1907_u16, 1913_u16, 1931_u16, 1933_u16,
            1949_u16, 1951_u16, 1973_u16, 1979_u16, 1987_u16, 1993_u16, 1997_u16, 1999_u16,
            2003_u16, 2011_u16, 2017_u16, 2027_u16, 2029_u16, 2039_u16, 2053_u16, 2063_u16,
            2069_u16, 2081_u16, 2083_u16, 2087_u16, 2089_u16, 2099_u16, 2111_u16, 2113_u16,
            2129_u16, 2131_u16, 2137_u16, 2141_u16, 2143_u16, 2153_u16, 2161_u16, 2179_u16,
            2203_u16, 2207_u16, 2213_u16, 2221_u16, 2237_u16, 2239_u16, 2243_u16, 2251_u16,
            2267_u16, 2269_u16, 2273_u16, 2281_u16, 2287_u16, 2293_u16, 2297_u16, 2309_u16,
            2311_u16, 2333_u16, 2339_u16, 2341_u16, 2347_u16, 2351_u16, 2357_u16, 2371_u16,
            2377_u16, 2381_u16, 2383_u16, 2389_u16, 2393_u16, 2399_u16, 2411_u16, 2417_u16,
            2423_u16, 2437_u16, 2441_u16, 2447_u16, 2459_u16, 2467_u16, 2473_u16, 2477_u16,
            2503_u16, 2521_u16, 2531_u16, 2539_u16, 2543_u16, 2549_u16, 2551_u16, 2557_u16,
            2579_u16, 2591_u16, 2593_u16, 2609_u16, 2617_u16, 2621_u16, 2633_u16, 2647_u16,
            2657_u16, 2659_u16, 2663_u16, 2671_u16, 2677_u16, 2683_u16, 2687_u16, 2689_u16,
            2693_u16, 2699_u16, 2707_u16, 2711_u16, 2713_u16, 2719_u16, 2729_u16, 2731_u16,
            2741_u16, 2749_u16, 2753_u16, 2767_u16, 2777_u16, 2789_u16, 2791_u16, 2797_u16,
            2801_u16, 2803_u16, 2819_u16, 2833_u16, 2837_u16, 2843_u16, 2851_u16, 2857_u16,
            2861_u16, 2879_u16, 2887_u16, 2897_u16, 2903_u16, 2909_u16, 2917_u16, 2927_u16,
            2939_u16, 2953_u16, 2957_u16, 2963_u16, 2969_u16, 2971_u16, 2999_u16, 3001_u16,
            3011_u16, 3019_u16, 3023_u16, 3037_u16, 3041_u16, 3049_u16, 3061_u16, 3067_u16,
            3079_u16, 3083_u16, 3089_u16, 3109_u16, 3119_u16, 3121_u16, 3137_u16, 3163_u16,
            3167_u16, 3169_u16, 3181_u16, 3187_u16, 3191_u16, 3203_u16, 3209_u16, 3217_u16,
            3221_u16, 3229_u16, 3251_u16, 3253_u16, 3257_u16, 3259_u16, 3271_u16, 3299_u16,
            3301_u16, 3307_u16, 3313_u16, 3319_u16, 3323_u16, 3329_u16, 3331_u16, 3343_u16,
            3347_u16, 3359_u16, 3361_u16, 3371_u16, 3373_u16, 3389_u16, 3391_u16, 3407_u16,
            3413_u16, 3433_u16, 3449_u16, 3457_u16, 3461_u16, 3463_u16, 3467_u16, 3469_u16,
            3491_u16, 3499_u16, 3511_u16, 3517_u16, 3527_u16, 3529_u16, 3533_u16, 3539_u16,
            3541_u16, 3547_u16, 3557_u16, 3559_u16, 3571_u16, 3581_u16, 3583_u16, 3593_u16,
            3607_u16, 3613_u16, 3617_u16, 3623_u16, 3631_u16, 3637_u16, 3643_u16, 3659_u16,
            3671_u16, 3673_u16, 3677_u16, 3691_u16, 3697_u16, 3701_u16, 3709_u16, 3719_u16,
            3727_u16, 3733_u16, 3739_u16, 3761_u16, 3767_u16, 3769_u16, 3779_u16, 3793_u16,
            3797_u16, 3803_u16, 3821_u16, 3823_u16, 3833_u16, 3847_u16, 3851_u16, 3853_u16,
            3863_u16, 3877_u16, 3881_u16, 3889_u16, 3907_u16, 3911_u16, 3917_u16, 3919_u16,
            3923_u16, 3929_u16, 3931_u16, 3943_u16, 3947_u16, 3967_u16, 3989_u16, 4001_u16,
            4003_u16, 4007_u16, 4013_u16, 4019_u16, 4021_u16, 4027_u16, 4049_u16, 4051_u16,
            4057_u16, 4073_u16, 4079_u16, 4091_u16, 4093_u16, 4099_u16, 4111_u16, 4127_u16,
            4129_u16, 4133_u16, 4139_u16, 4153_u16, 4157_u16, 4159_u16, 4177_u16, 4201_u16,
            4211_u16, 4217_u16, 4219_u16, 4229_u16, 4231_u16, 4241_u16, 4243_u16, 4253_u16,
            4259_u16, 4261_u16, 4271_u16, 4273_u16, 4283_u16, 4289_u16, 4297_u16, 4327_u16,
            4337_u16, 4339_u16, 4349_u16, 4357_u16, 4363_u16, 4373_u16, 4391_u16, 4397_u16,
            4409_u16, 4421_u16, 4423_u16, 4441_u16, 4447_u16, 4451_u16, 4457_u16, 4463_u16,
            4481_u16, 4483_u16, 4493_u16, 4507_u16, 4513_u16, 4517_u16, 4519_u16, 4523_u16,
            4547_u16, 4549_u16, 4561_u16, 4567_u16, 4583_u16, 4591_u16, 4597_u16, 4603_u16,
            4621_u16, 4637_u16, 4639_u16, 4643_u16, 4649_u16, 4651_u16, 4657_u16, 4663_u16,
            4673_u16, 4679_u16, 4691_u16, 4703_u16, 4721_u16, 4723_u16, 4729_u16, 4733_u16,
            4751_u16, 4759_u16, 4783_u16, 4787_u16, 4789_u16, 4793_u16, 4799_u16, 4801_u16,
            4813_u16, 4817_u16, 4831_u16, 4861_u16, 4871_u16, 4877_u16, 4889_u16, 4903_u16,
            4909_u16, 4919_u16, 4931_u16, 4933_u16, 4937_u16, 4943_u16, 4951_u16, 4957_u16,
            4967_u16, 4969_u16, 4973_u16, 4987_u16, 4993_u16, 4999_u16, 5003_u16, 5009_u16,
            5011_u16, 5021_u16, 5023_u16, 5039_u16, 5051_u16, 5059_u16, 5077_u16, 5081_u16,
            5087_u16, 5099_u16, 5101_u16, 5107_u16, 5113_u16, 5119_u16, 5147_u16, 5153_u16,
            5167_u16, 5171_u16, 5179_u16, 5189_u16, 5197_u16, 5209_u16, 5227_u16, 5231_u16,
            5233_u16, 5237_u16, 5261_u16, 5273_u16, 5279_u16, 5281_u16, 5297_u16, 5303_u16,
            5309_u16, 5323_u16, 5333_u16, 5347_u16, 5351_u16, 5381_u16, 5387_u16, 5393_u16,
            5399_u16, 5407_u16, 5413_u16, 5417_u16, 5419_u16, 5431_u16, 5437_u16, 5441_u16,
            5443_u16, 5449_u16, 5471_u16, 5477_u16, 5479_u16, 5483_u16, 5501_u16, 5503_u16,
            5507_u16, 5519_u16, 5521_u16, 5527_u16, 5531_u16, 5557_u16, 5563_u16, 5569_u16,
            5573_u16, 5581_u16, 5591_u16, 5623_u16, 5639_u16, 5641_u16, 5647_u16, 5651_u16,
            5653_u16, 5657_u16, 5659_u16, 5669_u16, 5683_u16, 5689_u16, 5693_u16, 5701_u16,
            5711_u16, 5717_u16, 5737_u16, 5741_u16, 5743_u16, 5749_u16, 5779_u16, 5783_u16,
            5791_u16, 5801_u16, 5807_u16, 5813_u16, 5821_u16, 5827_u16, 5839_u16, 5843_u16,
            5849_u16, 5851_u16, 5857_u16, 5861_u16, 5867_u16, 5869_u16, 5879_u16, 5881_u16,
            5897_u16, 5903_u16, 5923_u16, 5927_u16, 5939_u16, 5953_u16, 5981_u16, 5987_u16,
            6007_u16, 6011_u16, 6029_u16, 6037_u16, 6043_u16, 6047_u16, 6053_u16, 6067_u16,
            6073_u16, 6079_u16, 6089_u16, 6091_u16, 6101_u16, 6113_u16, 6121_u16, 6131_u16,
            6133_u16, 6143_u16, 6151_u16, 6163_u16, 6173_u16, 6197_u16, 6199_u16, 6203_u16,
            6211_u16, 6217_u16, 6221_u16, 6229_u16, 6247_u16, 6257_u16, 6263_u16, 6269_u16,
            6271_u16, 6277_u16, 6287_u16, 6299_u16, 6301_u16, 6311_u16, 6317_u16, 6323_u16,
            6329_u16, 6337_u16, 6343_u16, 6353_u16, 6359_u16, 6361_u16, 6367_u16, 6373_u16,
            6379_u16, 6389_u16, 6397_u16, 6421_u16, 6427_u16, 6449_u16, 6451_u16, 6469_u16,
            6473_u16, 6481_u16, 6491_u16, 6521_u16, 6529_u16, 6547_u16, 6551_u16, 6553_u16,
            6563_u16, 6569_u16, 6571_u16, 6577_u16, 6581_u16, 6599_u16, 6607_u16, 6619_u16,
            6637_u16, 6653_u16, 6659_u16, 6661_u16, 6673_u16, 6679_u16, 6689_u16, 6691_u16,
            6701_u16, 6703_u16, 6709_u16, 6719_u16, 6733_u16, 6737_u16, 6761_u16, 6763_u16,
            6779_u16, 6781_u16, 6791_u16, 6793_u16, 6803_u16, 6823_u16, 6827_u16, 6829_u16,
            6833_u16, 6841_u16, 6857_u16, 6863_u16, 6869_u16, 6871_u16, 6883_u16, 6899_u16,
            6907_u16, 6911_u16, 6917_u16, 6947_u16, 6949_u16, 6959_u16, 6961_u16, 6967_u16,
            6971_u16, 6977_u16, 6983_u16, 6991_u16, 6997_u16, 7001_u16, 7013_u16, 7019_u16,
            7027_u16, 7039_u16, 7043_u16, 7057_u16, 7069_u16, 7079_u16, 7103_u16, 7109_u16,
            7121_u16, 7127_u16, 7129_u16, 7151_u16, 7159_u16, 7177_u16, 7187_u16, 7193_u16,
            7207_u16, 7211_u16, 7213_u16, 7219_u16, 7229_u16, 7237_u16, 7243_u16, 7247_u16,
            7253_u16, 7283_u16, 7297_u16, 7307_u16, 7309_u16, 7321_u16, 7331_u16, 7333_u16,
            7349_u16, 7351_u16, 7369_u16, 7393_u16, 7411_u16, 7417_u16, 7433_u16, 7451_u16,
            7457_u16, 7459_u16, 7477_u16, 7481_u16, 7487_u16, 7489_u16, 7499_u16, 7507_u16,
            7517_u16, 7523_u16, 7529_u16, 7537_u16, 7541_u16, 7547_u16, 7549_u16, 7559_u16,
            7561_u16, 7573_u16, 7577_u16, 7583_u16, 7589_u16, 7591_u16, 7603_u16, 7607_u16,
            7621_u16, 7639_u16, 7643_u16, 7649_u16, 7669_u16, 7673_u16, 7681_u16, 7687_u16,
            7691_u16, 7699_u16, 7703_u16, 7717_u16, 7723_u16, 7727_u16, 7741_u16, 7753_u16,
            7757_u16, 7759_u16, 7789_u16, 7793_u16, 7817_u16, 7823_u16, 7829_u16, 7841_u16,
            7853_u16, 7867_u16, 7873_u16, 7877_u16, 7879_u16, 7883_u16, 7901_u16, 7907_u16,
            7919_u16, 7927_u16, 7933_u16, 7937_u16, 7949_u16, 7951_u16, 7963_u16, 7993_u16,
            8009_u16, 8011_u16, 8017_u16, 8039_u16, 8053_u16, 8059_u16, 8069_u16, 8081_u16,
            8087_u16, 8089_u16, 8093_u16, 8101_u16, 8111_u16, 8117_u16, 8123_u16, 8147_u16,
            8161_u16, 8167_u16, 8171_u16, 8179_u16, 8191_u16, 8209_u16, 8219_u16, 8221_u16,
            8231_u16, 8233_u16, 8237_u16, 8243_u16, 8263_u16, 8269_u16, 8273_u16, 8287_u16,
            8291_u16, 8293_u16, 8297_u16, 8311_u16, 8317_u16, 8329_u16, 8353_u16, 8363_u16,
            8369_u16, 8377_u16, 8387_u16, 8389_u16, 8419_u16, 8423_u16, 8429_u16, 8431_u16,
            8443_u16, 8447_u16, 8461_u16, 8467_u16, 8501_u16, 8513_u16, 8521_u16, 8527_u16,
            8537_u16, 8539_u16, 8543_u16, 8563_u16, 8573_u16, 8581_u16, 8597_u16, 8599_u16,
            8609_u16, 8623_u16, 8627_u16, 8629_u16, 8641_u16, 8647_u16, 8663_u16, 8669_u16,
            8677_u16, 8681_u16, 8689_u16, 8693_u16, 8699_u16, 8707_u16, 8713_u16, 8719_u16,
            8731_u16, 8737_u16, 8741_u16, 8747_u16, 8753_u16, 8761_u16, 8779_u16, 8783_u16,
            8803_u16, 8807_u16, 8819_u16, 8821_u16, 8831_u16, 8837_u16, 8839_u16, 8849_u16,
            8861_u16, 8863_u16, 8867_u16, 8887_u16, 8893_u16, 8923_u16, 8929_u16, 8933_u16,
            8941_u16, 8951_u16, 8963_u16, 8969_u16, 8971_u16, 8999_u16, 9001_u16, 9007_u16,
            9011_u16, 9013_u16, 9029_u16, 9041_u16, 9043_u16, 9049_u16, 9059_u16, 9067_u16,
            9091_u16, 9103_u16, 9109_u16, 9127_u16, 9133_u16, 9137_u16, 9151_u16, 9157_u16,
            9161_u16, 9173_u16, 9181_u16, 9187_u16, 9199_u16, 9203_u16, 9209_u16, 9221_u16,
            9227_u16, 9239_u16, 9241_u16, 9257_u16, 9277_u16, 9281_u16, 9283_u16, 9293_u16,
            9311_u16, 9319_u16, 9323_u16, 9337_u16, 9341_u16, 9343_u16, 9349_u16, 9371_u16,
            9377_u16, 9391_u16, 9397_u16, 9403_u16, 9413_u16, 9419_u16, 9421_u16, 9431_u16,
            9433_u16, 9437_u16, 9439_u16, 9461_u16, 9463_u16, 9467_u16, 9473_u16, 9479_u16,
            9491_u16, 9497_u16, 9511_u16, 9521_u16, 9533_u16, 9539_u16, 9547_u16, 9551_u16,
            9587_u16, 9601_u16, 9613_u16, 9619_u16, 9623_u16, 9629_u16, 9631_u16, 9643_u16,
            9649_u16, 9661_u16, 9677_u16, 9679_u16, 9689_u16, 9697_u16, 9719_u16, 9721_u16,
            9733_u16, 9739_u16, 9743_u16, 9749_u16, 9767_u16, 9769_u16, 9781_u16, 9787_u16,
            9791_u16, 9803_u16, 9811_u16, 9817_u16, 9829_u16, 9833_u16, 9839_u16, 9851_u16,
            9857_u16, 9859_u16, 9871_u16, 9883_u16, 9887_u16, 9901_u16, 9907_u16, 9923_u16,
            9929_u16, 9931_u16, 9941_u16, 9949_u16, 9967_u16, 9973_u16, 10007_u16, 10009_u16,
            10037_u16, 10039_u16, 10061_u16, 10067_u16, 10069_u16, 10079_u16, 10091_u16, 10093_u16,
            10099_u16, 10103_u16, 10111_u16, 10133_u16, 10139_u16, 10141_u16, 10151_u16, 10159_u16,
            10163_u16, 10169_u16, 10177_u16, 10181_u16, 10193_u16, 10211_u16, 10223_u16, 10243_u16,
            10247_u16, 10253_u16, 10259_u16, 10267_u16, 10271_u16, 10273_u16, 10289_u16, 10301_u16,
            10303_u16, 10313_u16, 10321_u16, 10331_u16, 10333_u16, 10337_u16, 10343_u16, 10357_u16,
            10369_u16, 10391_u16, 10399_u16, 10427_u16, 10429_u16, 10433_u16, 10453_u16, 10457_u16,
            10459_u16, 10463_u16, 10477_u16, 10487_u16, 10499_u16, 10501_u16, 10513_u16, 10529_u16,
            10531_u16, 10559_u16, 10567_u16, 10589_u16, 10597_u16, 10601_u16, 10607_u16, 10613_u16,
            10627_u16, 10631_u16, 10639_u16, 10651_u16, 10657_u16, 10663_u16, 10667_u16, 10687_u16,
            10691_u16, 10709_u16, 10711_u16, 10723_u16, 10729_u16, 10733_u16, 10739_u16, 10753_u16,
            10771_u16, 10781_u16, 10789_u16, 10799_u16, 10831_u16, 10837_u16, 10847_u16, 10853_u16,
            10859_u16, 10861_u16, 10867_u16, 10883_u16, 10889_u16, 10891_u16, 10903_u16, 10909_u16,
            10937_u16, 10939_u16, 10949_u16, 10957_u16, 10973_u16, 10979_u16, 10987_u16, 10993_u16,
            11003_u16, 11027_u16, 11047_u16, 11057_u16, 11059_u16, 11069_u16, 11071_u16, 11083_u16,
            11087_u16, 11093_u16, 11113_u16, 11117_u16, 11119_u16, 11131_u16, 11149_u16, 11159_u16,
            11161_u16, 11171_u16, 11173_u16, 11177_u16, 11197_u16, 11213_u16, 11239_u16, 11243_u16,
            11251_u16, 11257_u16, 11261_u16, 11273_u16, 11279_u16, 11287_u16, 11299_u16, 11311_u16,
            11317_u16, 11321_u16, 11329_u16, 11351_u16, 11353_u16, 11369_u16, 11383_u16, 11393_u16,
            11399_u16, 11411_u16, 11423_u16, 11437_u16, 11443_u16, 11447_u16, 11467_u16, 11471_u16,
            11483_u16, 11489_u16, 11491_u16, 11497_u16, 11503_u16, 11519_u16, 11527_u16, 11549_u16,
            11551_u16, 11579_u16, 11587_u16, 11593_u16, 11597_u16, 11617_u16, 11621_u16, 11633_u16,
            11657_u16, 11677_u16, 11681_u16, 11689_u16, 11699_u16, 11701_u16, 11717_u16, 11719_u16,
            11731_u16, 11743_u16, 11777_u16, 11779_u16, 11783_u16, 11789_u16, 11801_u16, 11807_u16,
            11813_u16, 11821_u16, 11827_u16, 11831_u16, 11833_u16, 11839_u16, 11863_u16, 11867_u16,
            11887_u16, 11897_u16, 11903_u16, 11909_u16, 11923_u16, 11927_u16, 11933_u16, 11939_u16,
            11941_u16, 11953_u16, 11959_u16, 11969_u16, 11971_u16, 11981_u16, 11987_u16, 12007_u16,
            12011_u16, 12037_u16, 12041_u16, 12043_u16, 12049_u16, 12071_u16, 12073_u16, 12097_u16,
            12101_u16, 12107_u16, 12109_u16, 12113_u16, 12119_u16, 12143_u16, 12149_u16, 12157_u16,
            12161_u16, 12163_u16, 12197_u16, 12203_u16, 12211_u16, 12227_u16, 12239_u16, 12241_u16,
            12251_u16, 12253_u16, 12263_u16, 12269_u16, 12277_u16, 12281_u16, 12289_u16, 12301_u16,
            12323_u16, 12329_u16, 12343_u16, 12347_u16, 12373_u16, 12377_u16, 12379_u16, 12391_u16,
            12401_u16, 12409_u16, 12413_u16, 12421_u16, 12433_u16, 12437_u16, 12451_u16, 12457_u16,
            12473_u16, 12479_u16, 12487_u16, 12491_u16, 12497_u16, 12503_u16, 12511_u16, 12517_u16,
            12527_u16, 12539_u16, 12541_u16, 12547_u16, 12553_u16, 12569_u16, 12577_u16, 12583_u16,
            12589_u16, 12601_u16, 12611_u16, 12613_u16, 12619_u16, 12637_u16, 12641_u16, 12647_u16,
            12653_u16, 12659_u16, 12671_u16, 12689_u16, 12697_u16, 12703_u16, 12713_u16, 12721_u16,
            12739_u16, 12743_u16, 12757_u16, 12763_u16, 12781_u16, 12791_u16, 12799_u16, 12809_u16,
            12821_u16, 12823_u16, 12829_u16, 12841_u16, 12853_u16, 12889_u16, 12893_u16, 12899_u16,
            12907_u16, 12911_u16, 12917_u16, 12919_u16, 12923_u16, 12941_u16, 12953_u16, 12959_u16,
            12967_u16, 12973_u16, 12979_u16, 12983_u16, 13001_u16, 13003_u16, 13007_u16, 13009_u16,
            13033_u16, 13037_u16, 13043_u16, 13049_u16, 13063_u16, 13093_u16, 13099_u16, 13103_u16,
            13109_u16, 13121_u16, 13127_u16, 13147_u16, 13151_u16, 13159_u16, 13163_u16, 13171_u16,
            13177_u16, 13183_u16, 13187_u16, 13217_u16, 13219_u16, 13229_u16, 13241_u16, 13249_u16,
            13259_u16, 13267_u16, 13291_u16, 13297_u16, 13309_u16, 13313_u16, 13327_u16, 13331_u16,
            13337_u16, 13339_u16, 13367_u16, 13381_u16, 13397_u16, 13399_u16, 13411_u16, 13417_u16,
            13421_u16, 13441_u16, 13451_u16, 13457_u16, 13463_u16, 13469_u16, 13477_u16, 13487_u16,
            13499_u16, 13513_u16, 13523_u16, 13537_u16, 13553_u16, 13567_u16, 13577_u16, 13591_u16,
            13597_u16, 13613_u16, 13619_u16, 13627_u16, 13633_u16, 13649_u16, 13669_u16, 13679_u16,
            13681_u16, 13687_u16, 13691_u16, 13693_u16, 13697_u16, 13709_u16, 13711_u16, 13721_u16,
            13723_u16, 13729_u16, 13751_u16, 13757_u16, 13759_u16, 13763_u16, 13781_u16, 13789_u16,
            13799_u16, 13807_u16, 13829_u16, 13831_u16, 13841_u16, 13859_u16, 13873_u16, 13877_u16,
            13879_u16, 13883_u16, 13901_u16, 13903_u16, 13907_u16, 13913_u16, 13921_u16, 13931_u16,
            13933_u16, 13963_u16, 13967_u16, 13997_u16, 13999_u16, 14009_u16, 14011_u16, 14029_u16,
            14033_u16, 14051_u16, 14057_u16, 14071_u16, 14081_u16, 14083_u16, 14087_u16, 14107_u16,
            14143_u16, 14149_u16, 14153_u16, 14159_u16, 14173_u16, 14177_u16, 14197_u16, 14207_u16,
            14221_u16, 14243_u16, 14249_u16, 14251_u16, 14281_u16, 14293_u16, 14303_u16, 14321_u16,
            14323_u16, 14327_u16, 14341_u16, 14347_u16, 14369_u16, 14387_u16, 14389_u16, 14401_u16,
            14407_u16, 14411_u16, 14419_u16, 14423_u16, 14431_u16, 14437_u16, 14447_u16, 14449_u16,
            14461_u16, 14479_u16, 14489_u16, 14503_u16, 14519_u16, 14533_u16, 14537_u16, 14543_u16,
            14549_u16, 14551_u16, 14557_u16, 14561_u16, 14563_u16, 14591_u16, 14593_u16, 14621_u16,
            14627_u16, 14629_u16, 14633_u16, 14639_u16, 14653_u16, 14657_u16, 14669_u16, 14683_u16,
            14699_u16, 14713_u16, 14717_u16, 14723_u16, 14731_u16, 14737_u16, 14741_u16, 14747_u16,
            14753_u16, 14759_u16, 14767_u16, 14771_u16, 14779_u16, 14783_u16, 14797_u16, 14813_u16,
            14821_u16, 14827_u16, 14831_u16, 14843_u16, 14851_u16, 14867_u16, 14869_u16, 14879_u16,
            14887_u16, 14891_u16, 14897_u16, 14923_u16, 14929_u16, 14939_u16, 14947_u16, 14951_u16,
            14957_u16, 14969_u16, 14983_u16, 15013_u16, 15017_u16, 15031_u16, 15053_u16, 15061_u16,
            15073_u16, 15077_u16, 15083_u16, 15091_u16, 15101_u16, 15107_u16, 15121_u16, 15131_u16,
            15137_u16, 15139_u16, 15149_u16, 15161_u16, 15173_u16, 15187_u16, 15193_u16, 15199_u16,
            15217_u16, 15227_u16, 15233_u16, 15241_u16, 15259_u16, 15263_u16, 15269_u16, 15271_u16,
            15277_u16, 15287_u16, 15289_u16, 15299_u16, 15307_u16, 15313_u16, 15319_u16, 15329_u16,
            15331_u16, 15349_u16, 15359_u16, 15361_u16, 15373_u16, 15377_u16, 15383_u16, 15391_u16,
            15401_u16, 15413_u16, 15427_u16, 15439_u16, 15443_u16, 15451_u16, 15461_u16, 15467_u16,
            15473_u16, 15493_u16, 15497_u16, 15511_u16, 15527_u16, 15541_u16, 15551_u16, 15559_u16,
            15569_u16, 15581_u16, 15583_u16, 15601_u16, 15607_u16, 15619_u16, 15629_u16, 15641_u16,
            15643_u16, 15647_u16, 15649_u16, 15661_u16, 15667_u16, 15671_u16, 15679_u16, 15683_u16,
            15727_u16, 15731_u16, 15733_u16, 15737_u16, 15739_u16, 15749_u16, 15761_u16, 15767_u16,
            15773_u16, 15787_u16, 15791_u16, 15797_u16, 15803_u16, 15809_u16, 15817_u16, 15823_u16,
            15859_u16, 15877_u16, 15881_u16, 15887_u16, 15889_u16, 15901_u16, 15907_u16, 15913_u16,
            15919_u16, 15923_u16, 15937_u16, 15959_u16, 15971_u16, 15973_u16, 15991_u16, 16001_u16,
            16007_u16, 16033_u16, 16057_u16, 16061_u16, 16063_u16, 16067_u16, 16069_u16, 16073_u16,
            16087_u16, 16091_u16, 16097_u16, 16103_u16, 16111_u16, 16127_u16, 16139_u16, 16141_u16,
            16183_u16, 16187_u16, 16189_u16, 16193_u16, 16217_u16, 16223_u16, 16229_u16, 16231_u16,
            16249_u16, 16253_u16, 16267_u16, 16273_u16, 16301_u16, 16319_u16, 16333_u16, 16339_u16,
            16349_u16, 16361_u16, 16363_u16, 16369_u16, 16381_u16, 16411_u16, 16417_u16, 16421_u16,
            16427_u16, 16433_u16, 16447_u16, 16451_u16, 16453_u16, 16477_u16, 16481_u16, 16487_u16,
            16493_u16, 16519_u16, 16529_u16, 16547_u16, 16553_u16, 16561_u16, 16567_u16, 16573_u16,
            16603_u16, 16607_u16, 16619_u16, 16631_u16, 16633_u16, 16649_u16, 16651_u16, 16657_u16,
            16661_u16, 16673_u16, 16691_u16, 16693_u16, 16699_u16, 16703_u16, 16729_u16, 16741_u16,
            16747_u16, 16759_u16, 16763_u16, 16787_u16, 16811_u16, 16823_u16, 16829_u16, 16831_u16,
            16843_u16, 16871_u16, 16879_u16, 16883_u16, 16889_u16, 16901_u16, 16903_u16, 16921_u16,
            16927_u16, 16931_u16, 16937_u16, 16943_u16, 16963_u16, 16979_u16, 16981_u16, 16987_u16,
            16993_u16, 17011_u16, 17021_u16, 17027_u16, 17029_u16, 17033_u16, 17041_u16, 17047_u16,
            17053_u16, 17077_u16, 17093_u16, 17099_u16, 17107_u16, 17117_u16, 17123_u16, 17137_u16,
            17159_u16, 17167_u16, 17183_u16, 17189_u16, 17191_u16, 17203_u16, 17207_u16, 17209_u16,
            17231_u16, 17239_u16, 17257_u16, 17291_u16, 17293_u16, 17299_u16, 17317_u16, 17321_u16,
            17327_u16, 17333_u16, 17341_u16, 17351_u16, 17359_u16, 17377_u16, 17383_u16, 17387_u16,
            17389_u16, 17393_u16, 17401_u16, 17417_u16, 17419_u16, 17431_u16, 17443_u16, 17449_u16,
            17467_u16, 17471_u16, 17477_u16, 17483_u16, 17489_u16, 17491_u16, 17497_u16, 17509_u16,
            17519_u16, 17539_u16, 17551_u16, 17569_u16, 17573_u16, 17579_u16, 17581_u16, 17597_u16,
            17599_u16, 17609_u16, 17623_u16, 17627_u16, 17657_u16, 17659_u16, 17669_u16, 17681_u16,
            17683_u16, 17707_u16, 17713_u16, 17729_u16, 17737_u16, 17747_u16, 17749_u16, 17761_u16,
            17783_u16, 17789_u16, 17791_u16, 17807_u16, 17827_u16, 17837_u16, 17839_u16, 17851_u16,
            17863_u16, 17881_u16, 17891_u16, 17903_u16, 17909_u16, 17911_u16, 17921_u16, 17923_u16,
            17929_u16, 17939_u16, 17957_u16, 17959_u16, 17971_u16, 17977_u16, 17981_u16, 17987_u16,
            17989_u16, 18013_u16, 18041_u16, 18043_u16, 18047_u16, 18049_u16, 18059_u16, 18061_u16,
            18077_u16, 18089_u16, 18097_u16, 18119_u16, 18121_u16, 18127_u16, 18131_u16, 18133_u16,
            18143_u16, 18149_u16, 18169_u16, 18181_u16, 18191_u16, 18199_u16, 18211_u16, 18217_u16,
            18223_u16, 18229_u16, 18233_u16, 18251_u16, 18253_u16, 18257_u16, 18269_u16, 18287_u16,
            18289_u16, 18301_u16, 18307_u16, 18311_u16, 18313_u16, 18329_u16, 18341_u16, 18353_u16,
            18367_u16, 18371_u16, 18379_u16, 18397_u16, 18401_u16, 18413_u16, 18427_u16, 18433_u16,
            18439_u16, 18443_u16, 18451_u16, 18457_u16, 18461_u16, 18481_u16, 18493_u16, 18503_u16,
            18517_u16, 18521_u16, 18523_u16, 18539_u16, 18541_u16, 18553_u16, 18583_u16, 18587_u16,
            18593_u16, 18617_u16, 18637_u16, 18661_u16, 18671_u16, 18679_u16, 18691_u16, 18701_u16,
            18713_u16, 18719_u16, 18731_u16, 18743_u16, 18749_u16, 18757_u16, 18773_u16, 18787_u16,
            18793_u16, 18797_u16, 18803_u16, 18839_u16, 18859_u16, 18869_u16, 18899_u16, 18911_u16,
            18913_u16, 18917_u16, 18919_u16, 18947_u16, 18959_u16, 18973_u16, 18979_u16, 19001_u16,
            19009_u16, 19013_u16, 19031_u16, 19037_u16, 19051_u16, 19069_u16, 19073_u16, 19079_u16,
            19081_u16, 19087_u16, 19121_u16, 19139_u16, 19141_u16, 19157_u16, 19163_u16, 19181_u16,
            19183_u16, 19207_u16, 19211_u16, 19213_u16, 19219_u16, 19231_u16, 19237_u16, 19249_u16,
            19259_u16, 19267_u16, 19273_u16, 19289_u16, 19301_u16, 19309_u16, 19319_u16, 19333_u16,
            19373_u16, 19379_u16, 19381_u16, 19387_u16, 19391_u16, 19403_u16, 19417_u16, 19421_u16,
            19423_u16, 19427_u16, 19429_u16, 19433_u16, 19441_u16, 19447_u16, 19457_u16, 19463_u16,
            19469_u16, 19471_u16, 19477_u16, 19483_u16, 19489_u16, 19501_u16, 19507_u16, 19531_u16,
            19541_u16, 19543_u16, 19553_u16, 19559_u16, 19571_u16, 19577_u16, 19583_u16, 19597_u16,
            19603_u16, 19609_u16, 19661_u16, 19681_u16, 19687_u16, 19697_u16, 19699_u16, 19709_u16,
            19717_u16, 19727_u16, 19739_u16, 19751_u16, 19753_u16, 19759_u16, 19763_u16, 19777_u16,
            19793_u16, 19801_u16, 19813_u16, 19819_u16, 19841_u16, 19843_u16, 19853_u16, 19861_u16,
            19867_u16, 19889_u16, 19891_u16, 19913_u16, 19919_u16, 19927_u16, 19937_u16, 19949_u16,
            19961_u16, 19963_u16, 19973_u16, 19979_u16, 19991_u16, 19993_u16, 19997_u16, 20011_u16,
            20021_u16, 20023_u16, 20029_u16, 20047_u16, 20051_u16, 20063_u16, 20071_u16, 20089_u16,
            20101_u16, 20107_u16, 20113_u16, 20117_u16, 20123_u16, 20129_u16, 20143_u16, 20147_u16,
            20149_u16, 20161_u16, 20173_u16, 20177_u16, 20183_u16, 20201_u16, 20219_u16, 20231_u16,
            20233_u16, 20249_u16, 20261_u16, 20269_u16, 20287_u16, 20297_u16, 20323_u16, 20327_u16,
            20333_u16, 20341_u16, 20347_u16, 20353_u16, 20357_u16, 20359_u16, 20369_u16, 20389_u16,
            20393_u16, 20399_u16, 20407_u16, 20411_u16, 20431_u16, 20441_u16, 20443_u16, 20477_u16,
            20479_u16, 20483_u16, 20507_u16, 20509_u16, 20521_u16, 20533_u16, 20543_u16, 20549_u16,
            20551_u16, 20563_u16, 20593_u16, 20599_u16, 20611_u16, 20627_u16, 20639_u16, 20641_u16,
            20663_u16, 20681_u16, 20693_u16, 20707_u16, 20717_u16, 20719_u16, 20731_u16, 20743_u16,
            20747_u16, 20749_u16, 20753_u16, 20759_u16, 20771_u16, 20773_u16, 20789_u16, 20807_u16,
            20809_u16, 20849_u16, 20857_u16, 20873_u16, 20879_u16, 20887_u16, 20897_u16, 20899_u16,
            20903_u16, 20921_u16, 20929_u16, 20939_u16, 20947_u16, 20959_u16, 20963_u16, 20981_u16,
            20983_u16, 21001_u16, 21011_u16, 21013_u16, 21017_u16, 21019_u16, 21023_u16, 21031_u16,
            21059_u16, 21061_u16, 21067_u16, 21089_u16, 21101_u16, 21107_u16, 21121_u16, 21139_u16,
            21143_u16, 21149_u16, 21157_u16, 21163_u16, 21169_u16, 21179_u16, 21187_u16, 21191_u16,
            21193_u16, 21211_u16, 21221_u16, 21227_u16, 21247_u16, 21269_u16, 21277_u16, 21283_u16,
            21313_u16, 21317_u16, 21319_u16, 21323_u16, 21341_u16, 21347_u16, 21377_u16, 21379_u16,
            21383_u16, 21391_u16, 21397_u16, 21401_u16, 21407_u16, 21419_u16, 21433_u16, 21467_u16,
            21481_u16, 21487_u16, 21491_u16, 21493_u16, 21499_u16, 21503_u16, 21517_u16, 21521_u16,
            21523_u16, 21529_u16, 21557_u16, 21559_u16, 21563_u16, 21569_u16, 21577_u16, 21587_u16,
            21589_u16, 21599_u16, 21601_u16, 21611_u16, 21613_u16, 21617_u16, 21647_u16, 21649_u16,
            21661_u16, 21673_u16, 21683_u16, 21701_u16, 21713_u16, 21727_u16, 21737_u16, 21739_u16,
            21751_u16, 21757_u16, 21767_u16, 21773_u16, 21787_u16, 21799_u16, 21803_u16, 21817_u16,
            21821_u16, 21839_u16, 21841_u16, 21851_u16, 21859_u16, 21863_u16, 21871_u16, 21881_u16,
            21893_u16, 21911_u16, 21929_u16, 21937_u16, 21943_u16, 21961_u16, 21977_u16, 21991_u16,
            21997_u16, 22003_u16, 22013_u16, 22027_u16, 22031_u16, 22037_u16, 22039_u16, 22051_u16,
            22063_u16, 22067_u16, 22073_u16, 22079_u16, 22091_u16, 22093_u16, 22109_u16, 22111_u16,
            22123_u16, 22129_u16, 22133_u16, 22147_u16, 22153_u16, 22157_u16, 22159_u16, 22171_u16,
            22189_u16, 22193_u16, 22229_u16, 22247_u16, 22259_u16, 22271_u16, 22273_u16, 22277_u16,
            22279_u16, 22283_u16, 22291_u16, 22303_u16, 22307_u16, 22343_u16, 22349_u16, 22367_u16,
            22369_u16, 22381_u16, 22391_u16, 22397_u16, 22409_u16, 22433_u16, 22441_u16, 22447_u16,
            22453_u16, 22469_u16, 22481_u16, 22483_u16, 22501_u16, 22511_u16, 22531_u16, 22541_u16,
            22543_u16, 22549_u16, 22567_u16, 22571_u16, 22573_u16, 22613_u16, 22619_u16, 22621_u16,
            22637_u16, 22639_u16, 22643_u16, 22651_u16, 22669_u16, 22679_u16, 22691_u16, 22697_u16,
            22699_u16, 22709_u16, 22717_u16, 22721_u16, 22727_u16, 22739_u16, 22741_u16, 22751_u16,
            22769_u16, 22777_u16, 22783_u16, 22787_u16, 22807_u16, 22811_u16, 22817_u16, 22853_u16,
            22859_u16, 22861_u16, 22871_u16, 22877_u16, 22901_u16, 22907_u16, 22921_u16, 22937_u16,
            22943_u16, 22961_u16, 22963_u16, 22973_u16, 22993_u16, 23003_u16, 23011_u16, 23017_u16,
            23021_u16, 23027_u16, 23029_u16, 23039_u16, 23041_u16, 23053_u16, 23057_u16, 23059_u16,
            23063_u16, 23071_u16, 23081_u16, 23087_u16, 23099_u16, 23117_u16, 23131_u16, 23143_u16,
            23159_u16, 23167_u16, 23173_u16, 23189_u16, 23197_u16, 23201_u16, 23203_u16, 23209_u16,
            23227_u16, 23251_u16, 23269_u16, 23279_u16, 23291_u16, 23293_u16, 23297_u16, 23311_u16,
            23321_u16, 23327_u16, 23333_u16, 23339_u16, 23357_u16, 23369_u16, 23371_u16, 23399_u16,
            23417_u16, 23431_u16, 23447_u16, 23459_u16, 23473_u16, 23497_u16, 23509_u16, 23531_u16,
            23537_u16, 23539_u16, 23549_u16, 23557_u16, 23561_u16, 23563_u16, 23567_u16, 23581_u16,
            23593_u16, 23599_u16, 23603_u16, 23609_u16, 23623_u16, 23627_u16, 23629_u16, 23633_u16,
            23663_u16, 23669_u16, 23671_u16, 23677_u16, 23687_u16, 23689_u16, 23719_u16, 23741_u16,
            23743_u16, 23747_u16, 23753_u16, 23761_u16, 23767_u16, 23773_u16, 23789_u16, 23801_u16,
            23813_u16, 23819_u16, 23827_u16, 23831_u16, 23833_u16, 23857_u16, 23869_u16, 23873_u16,
            23879_u16, 23887_u16, 23893_u16, 23899_u16, 23909_u16, 23911_u16, 23917_u16, 23929_u16,
            23957_u16, 23971_u16, 23977_u16, 23981_u16, 23993_u16, 24001_u16, 24007_u16, 24019_u16,
            24023_u16, 24029_u16, 24043_u16, 24049_u16, 24061_u16, 24071_u16, 24077_u16, 24083_u16,
            24091_u16, 24097_u16, 24103_u16, 24107_u16, 24109_u16, 24113_u16, 24121_u16, 24133_u16,
            24137_u16, 24151_u16, 24169_u16, 24179_u16, 24181_u16, 24197_u16, 24203_u16, 24223_u16,
            24229_u16, 24239_u16, 24247_u16, 24251_u16, 24281_u16, 24317_u16, 24329_u16, 24337_u16,
            24359_u16, 24371_u16, 24373_u16, 24379_u16, 24391_u16, 24407_u16, 24413_u16, 24419_u16,
            24421_u16, 24439_u16, 24443_u16, 24469_u16, 24473_u16, 24481_u16, 24499_u16, 24509_u16,
            24517_u16, 24527_u16, 24533_u16, 24547_u16, 24551_u16, 24571_u16, 24593_u16, 24611_u16,
            24623_u16, 24631_u16, 24659_u16, 24671_u16, 24677_u16, 24683_u16, 24691_u16, 24697_u16,
            24709_u16, 24733_u16, 24749_u16, 24763_u16, 24767_u16, 24781_u16, 24793_u16, 24799_u16,
            24809_u16, 24821_u16, 24841_u16, 24847_u16, 24851_u16, 24859_u16, 24877_u16, 24889_u16,
            24907_u16, 24917_u16, 24919_u16, 24923_u16, 24943_u16, 24953_u16, 24967_u16, 24971_u16,
            24977_u16, 24979_u16, 24989_u16, 25013_u16, 25031_u16, 25033_u16, 25037_u16, 25057_u16,
            25073_u16, 25087_u16, 25097_u16, 25111_u16, 25117_u16, 25121_u16, 25127_u16, 25147_u16,
            25153_u16, 25163_u16, 25169_u16, 25171_u16, 25183_u16, 25189_u16, 25219_u16, 25229_u16,
            25237_u16, 25243_u16, 25247_u16, 25253_u16, 25261_u16, 25301_u16, 25303_u16, 25307_u16,
            25309_u16, 25321_u16, 25339_u16, 25343_u16, 25349_u16, 25357_u16, 25367_u16, 25373_u16,
            25391_u16, 25409_u16, 25411_u16, 25423_u16, 25439_u16, 25447_u16, 25453_u16, 25457_u16,
            25463_u16, 25469_u16, 25471_u16, 25523_u16, 25537_u16, 25541_u16, 25561_u16, 25577_u16,
            25579_u16, 25583_u16, 25589_u16, 25601_u16, 25603_u16, 25609_u16, 25621_u16, 25633_u16,
            25639_u16, 25643_u16, 25657_u16, 25667_u16, 25673_u16, 25679_u16, 25693_u16, 25703_u16,
            25717_u16, 25733_u16, 25741_u16, 25747_u16, 25759_u16, 25763_u16, 25771_u16, 25793_u16,
            25799_u16, 25801_u16, 25819_u16, 25841_u16, 25847_u16, 25849_u16, 25867_u16, 25873_u16,
            25889_u16, 25903_u16, 25913_u16, 25919_u16, 25931_u16, 25933_u16, 25939_u16, 25943_u16,
            25951_u16, 25969_u16, 25981_u16, 25997_u16, 25999_u16, 26003_u16, 26017_u16, 26021_u16,
            26029_u16, 26041_u16, 26053_u16, 26083_u16, 26099_u16, 26107_u16, 26111_u16, 26113_u16,
            26119_u16, 26141_u16, 26153_u16, 26161_u16, 26171_u16, 26177_u16, 26183_u16, 26189_u16,
            26203_u16, 26209_u16, 26227_u16, 26237_u16, 26249_u16, 26251_u16, 26261_u16, 26263_u16,
            26267_u16, 26293_u16, 26297_u16, 26309_u16, 26317_u16, 26321_u16, 26339_u16, 26347_u16,
            26357_u16, 26371_u16, 26387_u16, 26393_u16, 26399_u16, 26407_u16, 26417_u16, 26423_u16,
            26431_u16, 26437_u16, 26449_u16, 26459_u16, 26479_u16, 26489_u16, 26497_u16, 26501_u16,
            26513_u16, 26539_u16, 26557_u16, 26561_u16, 26573_u16, 26591_u16, 26597_u16, 26627_u16,
            26633_u16, 26641_u16, 26647_u16, 26669_u16, 26681_u16, 26683_u16, 26687_u16, 26693_u16,
            26699_u16, 26701_u16, 26711_u16, 26713_u16, 26717_u16, 26723_u16, 26729_u16, 26731_u16,
            26737_u16, 26759_u16, 26777_u16, 26783_u16, 26801_u16, 26813_u16, 26821_u16, 26833_u16,
            26839_u16, 26849_u16, 26861_u16, 26863_u16, 26879_u16, 26881_u16, 26891_u16, 26893_u16,
            26903_u16, 26921_u16, 26927_u16, 26947_u16, 26951_u16, 26953_u16, 26959_u16, 26981_u16,
            26987_u16, 26993_u16, 27011_u16, 27017_u16, 27031_u16, 27043_u16, 27059_u16, 27061_u16,
            27067_u16, 27073_u16, 27077_u16, 27091_u16, 27103_u16, 27107_u16, 27109_u16, 27127_u16,
            27143_u16, 27179_u16, 27191_u16, 27197_u16, 27211_u16, 27239_u16, 27241_u16, 27253_u16,
            27259_u16, 27271_u16, 27277_u16, 27281_u16, 27283_u16, 27299_u16, 27329_u16, 27337_u16,
            27361_u16, 27367_u16, 27397_u16, 27407_u16, 27409_u16, 27427_u16, 27431_u16, 27437_u16,
            27449_u16, 27457_u16, 27479_u16, 27481_u16, 27487_u16, 27509_u16, 27527_u16, 27529_u16,
            27539_u16, 27541_u16, 27551_u16, 27581_u16, 27583_u16, 27611_u16, 27617_u16, 27631_u16,
            27647_u16, 27653_u16, 27673_u16, 27689_u16, 27691_u16, 27697_u16, 27701_u16, 27733_u16,
            27737_u16, 27739_u16, 27743_u16, 27749_u16, 27751_u16, 27763_u16, 27767_u16, 27773_u16,
            27779_u16, 27791_u16, 27793_u16, 27799_u16, 27803_u16, 27809_u16, 27817_u16, 27823_u16,
            27827_u16, 27847_u16, 27851_u16, 27883_u16, 27893_u16, 27901_u16, 27917_u16, 27919_u16,
            27941_u16, 27943_u16, 27947_u16, 27953_u16, 27961_u16, 27967_u16, 27983_u16, 27997_u16,
            28001_u16, 28019_u16, 28027_u16, 28031_u16, 28051_u16, 28057_u16, 28069_u16, 28081_u16,
            28087_u16, 28097_u16, 28099_u16, 28109_u16, 28111_u16, 28123_u16, 28151_u16, 28163_u16,
            28181_u16, 28183_u16, 28201_u16, 28211_u16, 28219_u16, 28229_u16, 28277_u16, 28279_u16,
            28283_u16, 28289_u16, 28297_u16, 28307_u16, 28309_u16, 28319_u16, 28349_u16, 28351_u16,
            28387_u16, 28393_u16, 28403_u16, 28409_u16, 28411_u16, 28429_u16, 28433_u16, 28439_u16,
            28447_u16, 28463_u16, 28477_u16, 28493_u16, 28499_u16, 28513_u16, 28517_u16, 28537_u16,
            28541_u16, 28547_u16, 28549_u16, 28559_u16, 28571_u16, 28573_u16, 28579_u16, 28591_u16,
            28597_u16, 28603_u16, 28607_u16, 28619_u16, 28621_u16, 28627_u16, 28631_u16, 28643_u16,
            28649_u16, 28657_u16, 28661_u16, 28663_u16, 28669_u16, 28687_u16, 28697_u16, 28703_u16,
            28711_u16, 28723_u16, 28729_u16, 28751_u16, 28753_u16, 28759_u16, 28771_u16, 28789_u16,
            28793_u16, 28807_u16, 28813_u16, 28817_u16, 28837_u16, 28843_u16, 28859_u16, 28867_u16,
            28871_u16, 28879_u16, 28901_u16, 28909_u16, 28921_u16, 28927_u16, 28933_u16, 28949_u16,
            28961_u16, 28979_u16, 29009_u16, 29017_u16, 29021_u16, 29023_u16, 29027_u16, 29033_u16,
            29059_u16, 29063_u16, 29077_u16, 29101_u16, 29123_u16, 29129_u16, 29131_u16, 29137_u16,
            29147_u16, 29153_u16, 29167_u16, 29173_u16, 29179_u16, 29191_u16, 29201_u16, 29207_u16,
            29209_u16, 29221_u16, 29231_u16, 29243_u16, 29251_u16, 29269_u16, 29287_u16, 29297_u16,
            29303_u16, 29311_u16, 29327_u16, 29333_u16, 29339_u16, 29347_u16, 29363_u16, 29383_u16,
            29387_u16, 29389_u16, 29399_u16, 29401_u16, 29411_u16, 29423_u16, 29429_u16, 29437_u16,
            29443_u16, 29453_u16, 29473_u16, 29483_u16, 29501_u16, 29527_u16, 29531_u16, 29537_u16,
            29567_u16, 29569_u16, 29573_u16, 29581_u16, 29587_u16, 29599_u16, 29611_u16, 29629_u16,
            29633_u16, 29641_u16, 29663_u16, 29669_u16, 29671_u16, 29683_u16, 29717_u16, 29723_u16,
            29741_u16, 29753_u16, 29759_u16, 29761_u16, 29789_u16, 29803_u16, 29819_u16, 29833_u16,
            29837_u16, 29851_u16, 29863_u16, 29867_u16, 29873_u16, 29879_u16, 29881_u16, 29917_u16,
            29921_u16, 29927_u16, 29947_u16, 29959_u16, 29983_u16, 29989_u16, 30011_u16, 30013_u16,
            30029_u16, 30047_u16, 30059_u16, 30071_u16, 30089_u16, 30091_u16, 30097_u16, 30103_u16,
            30109_u16, 30113_u16, 30119_u16, 30133_u16, 30137_u16, 30139_u16, 30161_u16, 30169_u16,
            30181_u16, 30187_u16, 30197_u16, 30203_u16, 30211_u16, 30223_u16, 30241_u16, 30253_u16,
            30259_u16, 30269_u16, 30271_u16, 30293_u16, 30307_u16, 30313_u16, 30319_u16, 30323_u16,
            30341_u16, 30347_u16, 30367_u16, 30389_u16, 30391_u16, 30403_u16, 30427_u16, 30431_u16,
            30449_u16, 30467_u16, 30469_u16, 30491_u16, 30493_u16, 30497_u16, 30509_u16, 30517_u16,
            30529_u16, 30539_u16, 30553_u16, 30557_u16, 30559_u16, 30577_u16, 30593_u16, 30631_u16,
            30637_u16, 30643_u16, 30649_u16, 30661_u16, 30671_u16, 30677_u16, 30689_u16, 30697_u16,
            30703_u16, 30707_u16, 30713_u16, 30727_u16, 30757_u16, 30763_u16, 30773_u16, 30781_u16,
            30803_u16, 30809_u16, 30817_u16, 30829_u16, 30839_u16, 30841_u16, 30851_u16, 30853_u16,
            30859_u16, 30869_u16, 30871_u16, 30881_u16, 30893_u16, 30911_u16, 30931_u16, 30937_u16,
            30941_u16, 30949_u16, 30971_u16, 30977_u16, 30983_u16, 31013_u16, 31019_u16, 31033_u16,
            31039_u16, 31051_u16, 31063_u16, 31069_u16, 31079_u16, 31081_u16, 31091_u16, 31121_u16,
            31123_u16, 31139_u16, 31147_u16, 31151_u16, 31153_u16, 31159_u16, 31177_u16, 31181_u16,
            31183_u16, 31189_u16, 31193_u16, 31219_u16, 31223_u16, 31231_u16, 31237_u16, 31247_u16,
            31249_u16, 31253_u16, 31259_u16, 31267_u16, 31271_u16, 31277_u16, 31307_u16, 31319_u16,
            31321_u16, 31327_u16, 31333_u16, 31337_u16, 31357_u16, 31379_u16, 31387_u16, 31391_u16,
            31393_u16, 31397_u16, 31469_u16, 31477_u16, 31481_u16, 31489_u16, 31511_u16, 31513_u16,
            31517_u16, 31531_u16, 31541_u16, 31543_u16, 31547_u16, 31567_u16, 31573_u16, 31583_u16,
            31601_u16, 31607_u16, 31627_u16, 31643_u16, 31649_u16, 31657_u16, 31663_u16, 31667_u16,
            31687_u16, 31699_u16, 31721_u16, 31723_u16, 31727_u16, 31729_u16, 31741_u16, 31751_u16,
            31769_u16, 31771_u16, 31793_u16, 31799_u16, 31817_u16, 31847_u16, 31849_u16, 31859_u16,
            31873_u16, 31883_u16, 31891_u16, 31907_u16, 31957_u16, 31963_u16, 31973_u16, 31981_u16,
            31991_u16, 32003_u16, 32009_u16, 32027_u16, 32029_u16, 32051_u16, 32057_u16, 32059_u16,
            32063_u16, 32069_u16, 32077_u16, 32083_u16, 32089_u16, 32099_u16, 32117_u16, 32119_u16,
            32141_u16, 32143_u16, 32159_u16, 32173_u16, 32183_u16, 32189_u16, 32191_u16, 32203_u16,
            32213_u16, 32233_u16, 32237_u16, 32251_u16, 32257_u16, 32261_u16, 32297_u16, 32299_u16,
            32303_u16, 32309_u16, 32321_u16, 32323_u16, 32327_u16, 32341_u16, 32353_u16, 32359_u16,
            32363_u16, 32369_u16, 32371_u16, 32377_u16, 32381_u16, 32401_u16, 32411_u16, 32413_u16,
            32423_u16, 32429_u16, 32441_u16, 32443_u16, 32467_u16, 32479_u16, 32491_u16, 32497_u16,
            32503_u16, 32507_u16, 32531_u16, 32533_u16, 32537_u16, 32561_u16, 32563_u16, 32569_u16,
            32573_u16, 32579_u16, 32587_u16, 32603_u16, 32609_u16, 32611_u16, 32621_u16, 32633_u16,
            32647_u16, 32653_u16, 32687_u16, 32693_u16, 32707_u16, 32713_u16, 32717_u16, 32719_u16,
        ]
    
    })
}

/// The static, initialised exactly once.
pub static primeTable_0: std::sync::OnceLock<primeTable_0_SyncCell<[u16; 3511]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn primeTable_0_get() -> &'static [u16; 3511] {
    &primeTable_0.get_or_init(|| unsafe { __static_init_primeTable_0() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn primeTable_0_get_mut() -> &'static mut [u16; 3511] {
    let cell = primeTable_0.get_or_init(|| unsafe { __static_init_primeTable_0() });
    &mut (*(cell as *const primeTable_0_SyncCell<[u16; 3511]> as *mut primeTable_0_SyncCell<[u16; 3511]>)).0
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct anon_82 {
    pub C3: u8,
    pub C2: u8,
    pub C1: u8,
    pub C0: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union Int {
    pub Long: u32,
    pub Char: anon_82,
}
impl Default for Int {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
impl BlowfishEngine {
pub unsafe fn Submit_Key(this: *mut Self, mut key: *const c_void, mut length: i32) {
        assert!(((length) <= (anon_16_MAX_KEY_LENGTH as i32)));
        {
            let mut __tmp_0 = { ((*this).P_Encrypt.as_mut_ptr() as *mut c_void) };
            if ::std::mem::size_of::<[u32; 18]>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    ((*P_Init_18_get_mut()).as_ptr()
                        as *const c_void),
                    __tmp_0,
                    ::std::mem::size_of::<[u32; 18]>(),
                )
            }
            __tmp_0
        };
        {
            let mut __tmp_1 = { ((*this).P_Decrypt.as_mut_ptr() as *mut c_void) };
            if ::std::mem::size_of::<[u32; 18]>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    ((*P_Init_18_get_mut()).as_ptr()
                        as *const c_void),
                    __tmp_1,
                    ::std::mem::size_of::<[u32; 18]>(),
                )
            }
            __tmp_1
        };
        {
            let mut __tmp_2 = { ((*this).bf_S.as_mut_ptr() as *mut c_void) };
            if ::std::mem::size_of::<[[u32; 256]; 4]>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    ((*S_Init_19_get_mut()).as_ptr()
                        as *const c_void),
                    __tmp_2,
                    ::std::mem::size_of::<[[u32; 256]; 4]>(),
                )
            }
            __tmp_2
        };
        if ((key).is_null()) || ((length) == (0)) {
            (*this).IsKeyed = false;
            return;
        }
        let mut j: i32 = 0;
        let mut key_ptr: *const u8 = (key as *const u8);
        let mut p_ptr: *mut u32 = (&mut (*this).P_Encrypt[(0) as usize] as *mut u32);
        {
            let mut index: i32 = 0;
            'loop_: while ((index) < ((anon_17_ROUNDS as i32) + (2))) {
                'for_body: {
                    let mut data: u32 = 0_u32;
                    data = (((data) << (8))
                        | ((*key_ptr.offset(((j.postfix_inc()) % (length)) as isize)) as u32));
                    data = (((data) << (8))
                        | ((*key_ptr.offset(((j.postfix_inc()) % (length)) as isize)) as u32));
                    data = (((data) << (8))
                        | ((*key_ptr.offset(((j.postfix_inc()) % (length)) as isize)) as u32));
                    data = (((data) << (8))
                        | ((*key_ptr.offset(((j.postfix_inc()) % (length)) as isize)) as u32));
                    (*p_ptr.postfix_inc()) ^= data;
                }
                index.postfix_inc();
            }
        }
        let mut left: u32 = 0_u32;
        let mut right: u32 = 0_u32;
        let mut p_en: *mut u32 = (&mut (*this).P_Encrypt[(0) as usize] as *mut u32);
        let mut p_de: *mut u32 =
            (&mut (*this).P_Decrypt[((anon_17_ROUNDS as i32) + (1)) as usize] as *mut u32);
        {
            let mut p_index: i32 = 0;
            'loop_: while ((p_index) < ((anon_17_ROUNDS as i32) + (2))) {
                'for_body: {
                    (unsafe { BlowfishEngine::Sub_Key_Encrypt(this, &mut left, &mut right) });
                    (*p_en.postfix_inc()) = left;
                    (*p_en.postfix_inc()) = right;
                    (*p_de.postfix_dec()) = left;
                    (*p_de.postfix_dec()) = right;
                }
                p_index += 2;
            }
        }
        {
            let mut sbox_index: i32 = 0;
            'loop_: while ((sbox_index) < (4)) {
                'for_body: {
                    {
                        let mut ss_index: i32 = 0;
                        'loop__3: while ((ss_index) < ((((127) * (2)) + (1)) + (1))) {
                            'for_body_3: {
                                (unsafe {
                                    BlowfishEngine::Sub_Key_Encrypt(this, &mut left, &mut right)
                                });
                                (*this).bf_S[(sbox_index) as usize][(ss_index) as usize] = left;
                                (*this).bf_S[(sbox_index) as usize][((ss_index) + (1)) as usize] =
                                    right;
                            }
                            ss_index += 2;
                        }
                    }
                }
                sbox_index.postfix_inc();
            }
        }
        (*this).IsKeyed = true;
    }
pub unsafe fn Encrypt(
        this: *mut Self,
        mut plaintext: *const c_void,
        mut length: i32,
        mut cyphertext: *mut c_void,
    ) -> i32 {
        if ((plaintext).is_null()) || ((length) == (0)) {
            return (0);
        }
        if (cyphertext).is_null() {
            cyphertext = (plaintext as *mut c_void);
        }
        if (*this).IsKeyed {
            let mut blocks: i32 = ((length) / (anon_17_BYTES_PER_BLOCK as i32));
            {
                let mut index: i32 = 0;
                'loop_: while ((index) < (blocks)) {
                    'for_body: {
                        (unsafe {
                            let _ptable: *const u32 = ((*this).P_Encrypt.as_mut_ptr()).cast_const();
                            BlowfishEngine::Process_Block(this, plaintext, cyphertext, _ptable)
                        });
                        plaintext = ((plaintext as *mut c_char)
                            .offset((anon_17_BYTES_PER_BLOCK as i32) as isize)
                            as *const c_void);
                        cyphertext = ((cyphertext as *mut c_char)
                            .offset((anon_17_BYTES_PER_BLOCK as i32) as isize)
                            as *mut c_void);
                    }
                    index.postfix_inc();
                }
            }
            let mut encrypted: i32 = ((blocks) * (anon_17_BYTES_PER_BLOCK as i32));
            if ((encrypted) < (length)) {
                {
                    let mut __tmp_3 = { (((length) - (encrypted)) as usize) };
                    if __tmp_3 != 0 {
                        ::std::ptr::copy_nonoverlapping(plaintext, cyphertext, __tmp_3)
                    }
                    cyphertext
                };
            }
            return (encrypted);
        }
        if ((plaintext) != ((cyphertext).cast_const())) {
            {
                let mut __tmp_4 = { (length as usize) };
                if __tmp_4 != 0 {
                    ::std::ptr::copy_nonoverlapping(plaintext, cyphertext, __tmp_4)
                }
                cyphertext
            };
        }
        return (length);
    }
pub unsafe fn Decrypt(
        this: *mut Self,
        mut cyphertext: *const c_void,
        mut length: i32,
        mut plaintext: *mut c_void,
    ) -> i32 {
        if ((cyphertext).is_null()) || ((length) == (0)) {
            return (0);
        }
        if (plaintext).is_null() {
            plaintext = (cyphertext as *mut c_void);
        }
        if (*this).IsKeyed {
            let mut blocks: i32 = ((length) / (anon_17_BYTES_PER_BLOCK as i32));
            {
                let mut index: i32 = 0;
                'loop_: while ((index) < (blocks)) {
                    'for_body: {
                        (unsafe {
                            let _ptable: *const u32 = ((*this).P_Decrypt.as_mut_ptr()).cast_const();
                            BlowfishEngine::Process_Block(this, cyphertext, plaintext, _ptable)
                        });
                        cyphertext = ((cyphertext as *mut c_char)
                            .offset((anon_17_BYTES_PER_BLOCK as i32) as isize)
                            as *const c_void);
                        plaintext = ((plaintext as *mut c_char)
                            .offset((anon_17_BYTES_PER_BLOCK as i32) as isize)
                            as *mut c_void);
                    }
                    index.postfix_inc();
                }
            }
            let mut encrypted: i32 = ((blocks) * (anon_17_BYTES_PER_BLOCK as i32));
            if ((encrypted) < (length)) {
                {
                    let mut __tmp_5 = { (((length) - (encrypted)) as usize) };
                    if __tmp_5 != 0 {
                        ::std::ptr::copy_nonoverlapping(cyphertext, plaintext, __tmp_5)
                    }
                    plaintext
                };
            }
            return (encrypted);
        }
        if (((plaintext).cast_const()) != (cyphertext)) {
            {
                let mut __tmp_6 = { (length as usize) };
                if __tmp_6 != 0 {
                    ::std::ptr::copy_nonoverlapping(cyphertext, plaintext, __tmp_6)
                }
                plaintext
            };
        }
        return (length);
    }
unsafe fn Process_Block(
        this: *mut Self,
        mut plaintext: *const c_void,
        mut cyphertext: *mut c_void,
        mut ptable: *const u32,
    ) {
        let mut source: *const u8 = (plaintext as *const u8);
        let mut left: Int = <Int>::default();
        left.Char.C0 = (*source.postfix_inc());
        left.Char.C1 = (*source.postfix_inc());
        left.Char.C2 = (*source.postfix_inc());
        left.Char.C3 = (*source.postfix_inc());
        let mut right: Int = <Int>::default();
        right.Char.C0 = (*source.postfix_inc());
        right.Char.C1 = (*source.postfix_inc());
        right.Char.C2 = (*source.postfix_inc());
        right.Char.C3 = (*source);
        {
            let mut index: i32 = 0;
            'loop_: while ((index) < ((anon_17_ROUNDS as i32) / (2))) {
                'for_body: {
                    left.Long ^= (*ptable.postfix_inc());
                    right.Long ^= (((((*this).bf_S[(0) as usize][(left.Char.C0) as usize])
                        .wrapping_add((*this).bf_S[(1) as usize][(left.Char.C1) as usize]))
                        ^ ((*this).bf_S[(2) as usize][(left.Char.C2) as usize]))
                        .wrapping_add((*this).bf_S[(3) as usize][(left.Char.C3) as usize]));
                    right.Long ^= (*ptable.postfix_inc());
                    left.Long ^= (((((*this).bf_S[(0) as usize][(right.Char.C0) as usize])
                        .wrapping_add((*this).bf_S[(1) as usize][(right.Char.C1) as usize]))
                        ^ ((*this).bf_S[(2) as usize][(right.Char.C2) as usize]))
                        .wrapping_add((*this).bf_S[(3) as usize][(right.Char.C3) as usize]));
                }
                index.postfix_inc();
            }
        }
        left.Long ^= (*ptable.postfix_inc());
        right.Long ^= (*ptable);
        let mut out: *mut u8 = (cyphertext as *mut u8);
        (*out.postfix_inc()) = right.Char.C0;
        (*out.postfix_inc()) = right.Char.C1;
        (*out.postfix_inc()) = right.Char.C2;
        (*out.postfix_inc()) = right.Char.C3;
        (*out.postfix_inc()) = left.Char.C0;
        (*out.postfix_inc()) = left.Char.C1;
        (*out.postfix_inc()) = left.Char.C2;
        (*out) = left.Char.C3;
    }
unsafe fn Sub_Key_Encrypt(this: *mut Self, left: *mut u32, right: *mut u32) {
        let mut l: Int = <Int>::default();
        l.Long = (*left);
        let mut r: Int = <Int>::default();
        r.Long = (*right);
        {
            let mut index: i32 = 0;
            'loop_: while ((index) < (anon_17_ROUNDS as i32)) {
                'for_body: {
                    l.Long ^= (*this).P_Encrypt[(index) as usize];
                    r.Long ^= (((((*this).bf_S[(0) as usize][(l.Char.C0) as usize])
                        .wrapping_add((*this).bf_S[(1) as usize][(l.Char.C1) as usize]))
                        ^ ((*this).bf_S[(2) as usize][(l.Char.C2) as usize]))
                        .wrapping_add((*this).bf_S[(3) as usize][(l.Char.C3) as usize]));
                    r.Long ^= (*this).P_Encrypt[((index) + (1)) as usize];
                    l.Long ^= (((((*this).bf_S[(0) as usize][(r.Char.C0) as usize])
                        .wrapping_add((*this).bf_S[(1) as usize][(r.Char.C1) as usize]))
                        ^ ((*this).bf_S[(2) as usize][(r.Char.C2) as usize]))
                        .wrapping_add((*this).bf_S[(3) as usize][(r.Char.C3) as usize]));
                }
                index += 2;
            }
        }
        (*left) = ((r.Long) ^ ((*this).P_Encrypt[((anon_17_ROUNDS as i32) + (1)) as usize]));
        (*right) = ((l.Long) ^ ((*this).P_Encrypt[(anon_17_ROUNDS) as usize]));
    }
}

/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct P_Init_18_SyncCell<T>(T);
impl<T> std::ops::Deref for P_Init_18_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for P_Init_18_SyncCell<T> {}
unsafe impl<T> Send for P_Init_18_SyncCell<T> {}

unsafe fn __static_init_P_Init_18() -> P_Init_18_SyncCell<[u32; 18]> {
    P_Init_18_SyncCell(unsafe { 
    [
        608135816_u32,
        2242054355_u32,
        320440878_u32,
        57701188_u32,
        2752067618_u32,
        698298832_u32,
        137296536_u32,
        3964562569_u32,
        1160258022_u32,
        953160567_u32,
        3193202383_u32,
        887688300_u32,
        3232508343_u32,
        3380367581_u32,
        1065670069_u32,
        3041331479_u32,
        2450970073_u32,
        2306472731_u32,
    ]

    })
}

/// The static, initialised exactly once.
pub static P_Init_18: std::sync::OnceLock<P_Init_18_SyncCell<[u32; 18]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn P_Init_18_get() -> &'static [u32; 18] {
    &P_Init_18.get_or_init(|| unsafe { __static_init_P_Init_18() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn P_Init_18_get_mut() -> &'static mut [u32; 18] {
    let cell = P_Init_18.get_or_init(|| unsafe { __static_init_P_Init_18() });
    &mut (*(cell as *const P_Init_18_SyncCell<[u32; 18]> as *mut P_Init_18_SyncCell<[u32; 18]>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct S_Init_19_SyncCell<T>(T);
impl<T> std::ops::Deref for S_Init_19_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for S_Init_19_SyncCell<T> {}
unsafe impl<T> Send for S_Init_19_SyncCell<T> {}

unsafe fn __static_init_S_Init_19() -> S_Init_19_SyncCell<[[u32; 256]; 4]> {
    S_Init_19_SyncCell(unsafe { 
    [
        [
            3509652390_u32,
            2564797868_u32,
            805139163_u32,
            3491422135_u32,
            3101798381_u32,
            1780907670_u32,
            3128725573_u32,
            4046225305_u32,
            614570311_u32,
            3012652279_u32,
            134345442_u32,
            2240740374_u32,
            1667834072_u32,
            1901547113_u32,
            2757295779_u32,
            4103290238_u32,
            227898511_u32,
            1921955416_u32,
            1904987480_u32,
            2182433518_u32,
            2069144605_u32,
            3260701109_u32,
            2620446009_u32,
            720527379_u32,
            3318853667_u32,
            677414384_u32,
            3393288472_u32,
            3101374703_u32,
            2390351024_u32,
            1614419982_u32,
            1822297739_u32,
            2954791486_u32,
            3608508353_u32,
            3174124327_u32,
            2024746970_u32,
            1432378464_u32,
            3864339955_u32,
            2857741204_u32,
            1464375394_u32,
            1676153920_u32,
            1439316330_u32,
            715854006_u32,
            3033291828_u32,
            289532110_u32,
            2706671279_u32,
            2087905683_u32,
            3018724369_u32,
            1668267050_u32,
            732546397_u32,
            1947742710_u32,
            3462151702_u32,
            2609353502_u32,
            2950085171_u32,
            1814351708_u32,
            2050118529_u32,
            680887927_u32,
            999245976_u32,
            1800124847_u32,
            3300911131_u32,
            1713906067_u32,
            1641548236_u32,
            4213287313_u32,
            1216130144_u32,
            1575780402_u32,
            4018429277_u32,
            3917837745_u32,
            3693486850_u32,
            3949271944_u32,
            596196993_u32,
            3549867205_u32,
            258830323_u32,
            2213823033_u32,
            772490370_u32,
            2760122372_u32,
            1774776394_u32,
            2652871518_u32,
            566650946_u32,
            4142492826_u32,
            1728879713_u32,
            2882767088_u32,
            1783734482_u32,
            3629395816_u32,
            2517608232_u32,
            2874225571_u32,
            1861159788_u32,
            326777828_u32,
            3124490320_u32,
            2130389656_u32,
            2716951837_u32,
            967770486_u32,
            1724537150_u32,
            2185432712_u32,
            2364442137_u32,
            1164943284_u32,
            2105845187_u32,
            998989502_u32,
            3765401048_u32,
            2244026483_u32,
            1075463327_u32,
            1455516326_u32,
            1322494562_u32,
            910128902_u32,
            469688178_u32,
            1117454909_u32,
            936433444_u32,
            3490320968_u32,
            3675253459_u32,
            1240580251_u32,
            122909385_u32,
            2157517691_u32,
            634681816_u32,
            4142456567_u32,
            3825094682_u32,
            3061402683_u32,
            2540495037_u32,
            79693498_u32,
            3249098678_u32,
            1084186820_u32,
            1583128258_u32,
            426386531_u32,
            1761308591_u32,
            1047286709_u32,
            322548459_u32,
            995290223_u32,
            1845252383_u32,
            2603652396_u32,
            3431023940_u32,
            2942221577_u32,
            3202600964_u32,
            3727903485_u32,
            1712269319_u32,
            422464435_u32,
            3234572375_u32,
            1170764815_u32,
            3523960633_u32,
            3117677531_u32,
            1434042557_u32,
            442511882_u32,
            3600875718_u32,
            1076654713_u32,
            1738483198_u32,
            4213154764_u32,
            2393238008_u32,
            3677496056_u32,
            1014306527_u32,
            4251020053_u32,
            793779912_u32,
            2902807211_u32,
            842905082_u32,
            4246964064_u32,
            1395751752_u32,
            1040244610_u32,
            2656851899_u32,
            3396308128_u32,
            445077038_u32,
            3742853595_u32,
            3577915638_u32,
            679411651_u32,
            2892444358_u32,
            2354009459_u32,
            1767581616_u32,
            3150600392_u32,
            3791627101_u32,
            3102740896_u32,
            284835224_u32,
            4246832056_u32,
            1258075500_u32,
            768725851_u32,
            2589189241_u32,
            3069724005_u32,
            3532540348_u32,
            1274779536_u32,
            3789419226_u32,
            2764799539_u32,
            1660621633_u32,
            3471099624_u32,
            4011903706_u32,
            913787905_u32,
            3497959166_u32,
            737222580_u32,
            2514213453_u32,
            2928710040_u32,
            3937242737_u32,
            1804850592_u32,
            3499020752_u32,
            2949064160_u32,
            2386320175_u32,
            2390070455_u32,
            2415321851_u32,
            4061277028_u32,
            2290661394_u32,
            2416832540_u32,
            1336762016_u32,
            1754252060_u32,
            3520065937_u32,
            3014181293_u32,
            791618072_u32,
            3188594551_u32,
            3933548030_u32,
            2332172193_u32,
            3852520463_u32,
            3043980520_u32,
            413987798_u32,
            3465142937_u32,
            3030929376_u32,
            4245938359_u32,
            2093235073_u32,
            3534596313_u32,
            375366246_u32,
            2157278981_u32,
            2479649556_u32,
            555357303_u32,
            3870105701_u32,
            2008414854_u32,
            3344188149_u32,
            4221384143_u32,
            3956125452_u32,
            2067696032_u32,
            3594591187_u32,
            2921233993_u32,
            2428461_u32,
            544322398_u32,
            577241275_u32,
            1471733935_u32,
            610547355_u32,
            4027169054_u32,
            1432588573_u32,
            1507829418_u32,
            2025931657_u32,
            3646575487_u32,
            545086370_u32,
            48609733_u32,
            2200306550_u32,
            1653985193_u32,
            298326376_u32,
            1316178497_u32,
            3007786442_u32,
            2064951626_u32,
            458293330_u32,
            2589141269_u32,
            3591329599_u32,
            3164325604_u32,
            727753846_u32,
            2179363840_u32,
            146436021_u32,
            1461446943_u32,
            4069977195_u32,
            705550613_u32,
            3059967265_u32,
            3887724982_u32,
            4281599278_u32,
            3313849956_u32,
            1404054877_u32,
            2845806497_u32,
            146425753_u32,
            1854211946_u32,
        ],
        [
            1266315497_u32,
            3048417604_u32,
            3681880366_u32,
            3289982499_u32,
            2909710000_u32,
            1235738493_u32,
            2632868024_u32,
            2414719590_u32,
            3970600049_u32,
            1771706367_u32,
            1449415276_u32,
            3266420449_u32,
            422970021_u32,
            1963543593_u32,
            2690192192_u32,
            3826793022_u32,
            1062508698_u32,
            1531092325_u32,
            1804592342_u32,
            2583117782_u32,
            2714934279_u32,
            4024971509_u32,
            1294809318_u32,
            4028980673_u32,
            1289560198_u32,
            2221992742_u32,
            1669523910_u32,
            35572830_u32,
            157838143_u32,
            1052438473_u32,
            1016535060_u32,
            1802137761_u32,
            1753167236_u32,
            1386275462_u32,
            3080475397_u32,
            2857371447_u32,
            1040679964_u32,
            2145300060_u32,
            2390574316_u32,
            1461121720_u32,
            2956646967_u32,
            4031777805_u32,
            4028374788_u32,
            33600511_u32,
            2920084762_u32,
            1018524850_u32,
            629373528_u32,
            3691585981_u32,
            3515945977_u32,
            2091462646_u32,
            2486323059_u32,
            586499841_u32,
            988145025_u32,
            935516892_u32,
            3367335476_u32,
            2599673255_u32,
            2839830854_u32,
            265290510_u32,
            3972581182_u32,
            2759138881_u32,
            3795373465_u32,
            1005194799_u32,
            847297441_u32,
            406762289_u32,
            1314163512_u32,
            1332590856_u32,
            1866599683_u32,
            4127851711_u32,
            750260880_u32,
            613907577_u32,
            1450815602_u32,
            3165620655_u32,
            3734664991_u32,
            3650291728_u32,
            3012275730_u32,
            3704569646_u32,
            1427272223_u32,
            778793252_u32,
            1343938022_u32,
            2676280711_u32,
            2052605720_u32,
            1946737175_u32,
            3164576444_u32,
            3914038668_u32,
            3967478842_u32,
            3682934266_u32,
            1661551462_u32,
            3294938066_u32,
            4011595847_u32,
            840292616_u32,
            3712170807_u32,
            616741398_u32,
            312560963_u32,
            711312465_u32,
            1351876610_u32,
            322626781_u32,
            1910503582_u32,
            271666773_u32,
            2175563734_u32,
            1594956187_u32,
            70604529_u32,
            3617834859_u32,
            1007753275_u32,
            1495573769_u32,
            4069517037_u32,
            2549218298_u32,
            2663038764_u32,
            504708206_u32,
            2263041392_u32,
            3941167025_u32,
            2249088522_u32,
            1514023603_u32,
            1998579484_u32,
            1312622330_u32,
            694541497_u32,
            2582060303_u32,
            2151582166_u32,
            1382467621_u32,
            776784248_u32,
            2618340202_u32,
            3323268794_u32,
            2497899128_u32,
            2784771155_u32,
            503983604_u32,
            4076293799_u32,
            907881277_u32,
            423175695_u32,
            432175456_u32,
            1378068232_u32,
            4145222326_u32,
            3954048622_u32,
            3938656102_u32,
            3820766613_u32,
            2793130115_u32,
            2977904593_u32,
            26017576_u32,
            3274890735_u32,
            3194772133_u32,
            1700274565_u32,
            1756076034_u32,
            4006520079_u32,
            3677328699_u32,
            720338349_u32,
            1533947780_u32,
            354530856_u32,
            688349552_u32,
            3973924725_u32,
            1637815568_u32,
            332179504_u32,
            3949051286_u32,
            53804574_u32,
            2852348879_u32,
            3044236432_u32,
            1282449977_u32,
            3583942155_u32,
            3416972820_u32,
            4006381244_u32,
            1617046695_u32,
            2628476075_u32,
            3002303598_u32,
            1686838959_u32,
            431878346_u32,
            2686675385_u32,
            1700445008_u32,
            1080580658_u32,
            1009431731_u32,
            832498133_u32,
            3223435511_u32,
            2605976345_u32,
            2271191193_u32,
            2516031870_u32,
            1648197032_u32,
            4164389018_u32,
            2548247927_u32,
            300782431_u32,
            375919233_u32,
            238389289_u32,
            3353747414_u32,
            2531188641_u32,
            2019080857_u32,
            1475708069_u32,
            455242339_u32,
            2609103871_u32,
            448939670_u32,
            3451063019_u32,
            1395535956_u32,
            2413381860_u32,
            1841049896_u32,
            1491858159_u32,
            885456874_u32,
            4264095073_u32,
            4001119347_u32,
            1565136089_u32,
            3898914787_u32,
            1108368660_u32,
            540939232_u32,
            1173283510_u32,
            2745871338_u32,
            3681308437_u32,
            4207628240_u32,
            3343053890_u32,
            4016749493_u32,
            1699691293_u32,
            1103962373_u32,
            3625875870_u32,
            2256883143_u32,
            3830138730_u32,
            1031889488_u32,
            3479347698_u32,
            1535977030_u32,
            4236805024_u32,
            3251091107_u32,
            2132092099_u32,
            1774941330_u32,
            1199868427_u32,
            1452454533_u32,
            157007616_u32,
            2904115357_u32,
            342012276_u32,
            595725824_u32,
            1480756522_u32,
            206960106_u32,
            497939518_u32,
            591360097_u32,
            863170706_u32,
            2375253569_u32,
            3596610801_u32,
            1814182875_u32,
            2094937945_u32,
            3421402208_u32,
            1082520231_u32,
            3463918190_u32,
            2785509508_u32,
            435703966_u32,
            3908032597_u32,
            1641649973_u32,
            2842273706_u32,
            3305899714_u32,
            1510255612_u32,
            2148256476_u32,
            2655287854_u32,
            3276092548_u32,
            4258621189_u32,
            236887753_u32,
            3681803219_u32,
            274041037_u32,
            1734335097_u32,
            3815195456_u32,
            3317970021_u32,
            1899903192_u32,
            1026095262_u32,
            4050517792_u32,
            356393447_u32,
            2410691914_u32,
            3873677099_u32,
            3682840055_u32,
        ],
        [
            3913112168_u32,
            2491498743_u32,
            4132185628_u32,
            2489919796_u32,
            1091903735_u32,
            1979897079_u32,
            3170134830_u32,
            3567386728_u32,
            3557303409_u32,
            857797738_u32,
            1136121015_u32,
            1342202287_u32,
            507115054_u32,
            2535736646_u32,
            337727348_u32,
            3213592640_u32,
            1301675037_u32,
            2528481711_u32,
            1895095763_u32,
            1721773893_u32,
            3216771564_u32,
            62756741_u32,
            2142006736_u32,
            835421444_u32,
            2531993523_u32,
            1442658625_u32,
            3659876326_u32,
            2882144922_u32,
            676362277_u32,
            1392781812_u32,
            170690266_u32,
            3921047035_u32,
            1759253602_u32,
            3611846912_u32,
            1745797284_u32,
            664899054_u32,
            1329594018_u32,
            3901205900_u32,
            3045908486_u32,
            2062866102_u32,
            2865634940_u32,
            3543621612_u32,
            3464012697_u32,
            1080764994_u32,
            553557557_u32,
            3656615353_u32,
            3996768171_u32,
            991055499_u32,
            499776247_u32,
            1265440854_u32,
            648242737_u32,
            3940784050_u32,
            980351604_u32,
            3713745714_u32,
            1749149687_u32,
            3396870395_u32,
            4211799374_u32,
            3640570775_u32,
            1161844396_u32,
            3125318951_u32,
            1431517754_u32,
            545492359_u32,
            4268468663_u32,
            3499529547_u32,
            1437099964_u32,
            2702547544_u32,
            3433638243_u32,
            2581715763_u32,
            2787789398_u32,
            1060185593_u32,
            1593081372_u32,
            2418618748_u32,
            4260947970_u32,
            69676912_u32,
            2159744348_u32,
            86519011_u32,
            2512459080_u32,
            3838209314_u32,
            1220612927_u32,
            3339683548_u32,
            133810670_u32,
            1090789135_u32,
            1078426020_u32,
            1569222167_u32,
            845107691_u32,
            3583754449_u32,
            4072456591_u32,
            1091646820_u32,
            628848692_u32,
            1613405280_u32,
            3757631651_u32,
            526609435_u32,
            236106946_u32,
            48312990_u32,
            2942717905_u32,
            3402727701_u32,
            1797494240_u32,
            859738849_u32,
            992217954_u32,
            4005476642_u32,
            2243076622_u32,
            3870952857_u32,
            3732016268_u32,
            765654824_u32,
            3490871365_u32,
            2511836413_u32,
            1685915746_u32,
            3888969200_u32,
            1414112111_u32,
            2273134842_u32,
            3281911079_u32,
            4080962846_u32,
            172450625_u32,
            2569994100_u32,
            980381355_u32,
            4109958455_u32,
            2819808352_u32,
            2716589560_u32,
            2568741196_u32,
            3681446669_u32,
            3329971472_u32,
            1835478071_u32,
            660984891_u32,
            3704678404_u32,
            4045999559_u32,
            3422617507_u32,
            3040415634_u32,
            1762651403_u32,
            1719377915_u32,
            3470491036_u32,
            2693910283_u32,
            3642056355_u32,
            3138596744_u32,
            1364962596_u32,
            2073328063_u32,
            1983633131_u32,
            926494387_u32,
            3423689081_u32,
            2150032023_u32,
            4096667949_u32,
            1749200295_u32,
            3328846651_u32,
            309677260_u32,
            2016342300_u32,
            1779581495_u32,
            3079819751_u32,
            111262694_u32,
            1274766160_u32,
            443224088_u32,
            298511866_u32,
            1025883608_u32,
            3806446537_u32,
            1145181785_u32,
            168956806_u32,
            3641502830_u32,
            3584813610_u32,
            1689216846_u32,
            3666258015_u32,
            3200248200_u32,
            1692713982_u32,
            2646376535_u32,
            4042768518_u32,
            1618508792_u32,
            1610833997_u32,
            3523052358_u32,
            4130873264_u32,
            2001055236_u32,
            3610705100_u32,
            2202168115_u32,
            4028541809_u32,
            2961195399_u32,
            1006657119_u32,
            2006996926_u32,
            3186142756_u32,
            1430667929_u32,
            3210227297_u32,
            1314452623_u32,
            4074634658_u32,
            4101304120_u32,
            2273951170_u32,
            1399257539_u32,
            3367210612_u32,
            3027628629_u32,
            1190975929_u32,
            2062231137_u32,
            2333990788_u32,
            2221543033_u32,
            2438960610_u32,
            1181637006_u32,
            548689776_u32,
            2362791313_u32,
            3372408396_u32,
            3104550113_u32,
            3145860560_u32,
            296247880_u32,
            1970579870_u32,
            3078560182_u32,
            3769228297_u32,
            1714227617_u32,
            3291629107_u32,
            3898220290_u32,
            166772364_u32,
            1251581989_u32,
            493813264_u32,
            448347421_u32,
            195405023_u32,
            2709975567_u32,
            677966185_u32,
            3703036547_u32,
            1463355134_u32,
            2715995803_u32,
            1338867538_u32,
            1343315457_u32,
            2802222074_u32,
            2684532164_u32,
            233230375_u32,
            2599980071_u32,
            2000651841_u32,
            3277868038_u32,
            1638401717_u32,
            4028070440_u32,
            3237316320_u32,
            6314154_u32,
            819756386_u32,
            300326615_u32,
            590932579_u32,
            1405279636_u32,
            3267499572_u32,
            3150704214_u32,
            2428286686_u32,
            3959192993_u32,
            3461946742_u32,
            1862657033_u32,
            1266418056_u32,
            963775037_u32,
            2089974820_u32,
            2263052895_u32,
            1917689273_u32,
            448879540_u32,
            3550394620_u32,
            3981727096_u32,
            150775221_u32,
            3627908307_u32,
            1303187396_u32,
            508620638_u32,
            2975983352_u32,
            2726630617_u32,
            1817252668_u32,
            1876281319_u32,
            1457606340_u32,
            908771278_u32,
            3720792119_u32,
            3617206836_u32,
            2455994898_u32,
            1729034894_u32,
            1080033504_u32,
        ],
        [
            976866871_u32,
            3556439503_u32,
            2881648439_u32,
            1522871579_u32,
            1555064734_u32,
            1336096578_u32,
            3548522304_u32,
            2579274686_u32,
            3574697629_u32,
            3205460757_u32,
            3593280638_u32,
            3338716283_u32,
            3079412587_u32,
            564236357_u32,
            2993598910_u32,
            1781952180_u32,
            1464380207_u32,
            3163844217_u32,
            3332601554_u32,
            1699332808_u32,
            1393555694_u32,
            1183702653_u32,
            3581086237_u32,
            1288719814_u32,
            691649499_u32,
            2847557200_u32,
            2895455976_u32,
            3193889540_u32,
            2717570544_u32,
            1781354906_u32,
            1676643554_u32,
            2592534050_u32,
            3230253752_u32,
            1126444790_u32,
            2770207658_u32,
            2633158820_u32,
            2210423226_u32,
            2615765581_u32,
            2414155088_u32,
            3127139286_u32,
            673620729_u32,
            2805611233_u32,
            1269405062_u32,
            4015350505_u32,
            3341807571_u32,
            4149409754_u32,
            1057255273_u32,
            2012875353_u32,
            2162469141_u32,
            2276492801_u32,
            2601117357_u32,
            993977747_u32,
            3918593370_u32,
            2654263191_u32,
            753973209_u32,
            36408145_u32,
            2530585658_u32,
            25011837_u32,
            3520020182_u32,
            2088578344_u32,
            530523599_u32,
            2918365339_u32,
            1524020338_u32,
            1518925132_u32,
            3760827505_u32,
            3759777254_u32,
            1202760957_u32,
            3985898139_u32,
            3906192525_u32,
            674977740_u32,
            4174734889_u32,
            2031300136_u32,
            2019492241_u32,
            3983892565_u32,
            4153806404_u32,
            3822280332_u32,
            352677332_u32,
            2297720250_u32,
            60907813_u32,
            90501309_u32,
            3286998549_u32,
            1016092578_u32,
            2535922412_u32,
            2839152426_u32,
            457141659_u32,
            509813237_u32,
            4120667899_u32,
            652014361_u32,
            1966332200_u32,
            2975202805_u32,
            55981186_u32,
            2327461051_u32,
            676427537_u32,
            3255491064_u32,
            2882294119_u32,
            3433927263_u32,
            1307055953_u32,
            942726286_u32,
            933058658_u32,
            2468411793_u32,
            3933900994_u32,
            4215176142_u32,
            1361170020_u32,
            2001714738_u32,
            2830558078_u32,
            3274259782_u32,
            1222529897_u32,
            1679025792_u32,
            2729314320_u32,
            3714953764_u32,
            1770335741_u32,
            151462246_u32,
            3013232138_u32,
            1682292957_u32,
            1483529935_u32,
            471910574_u32,
            1539241949_u32,
            458788160_u32,
            3436315007_u32,
            1807016891_u32,
            3718408830_u32,
            978976581_u32,
            1043663428_u32,
            3165965781_u32,
            1927990952_u32,
            4200891579_u32,
            2372276910_u32,
            3208408903_u32,
            3533431907_u32,
            1412390302_u32,
            2931980059_u32,
            4132332400_u32,
            1947078029_u32,
            3881505623_u32,
            4168226417_u32,
            2941484381_u32,
            1077988104_u32,
            1320477388_u32,
            886195818_u32,
            18198404_u32,
            3786409000_u32,
            2509781533_u32,
            112762804_u32,
            3463356488_u32,
            1866414978_u32,
            891333506_u32,
            18488651_u32,
            661792760_u32,
            1628790961_u32,
            3885187036_u32,
            3141171499_u32,
            876946877_u32,
            2693282273_u32,
            1372485963_u32,
            791857591_u32,
            2686433993_u32,
            3759982718_u32,
            3167212022_u32,
            3472953795_u32,
            2716379847_u32,
            445679433_u32,
            3561995674_u32,
            3504004811_u32,
            3574258232_u32,
            54117162_u32,
            3331405415_u32,
            2381918588_u32,
            3769707343_u32,
            4154350007_u32,
            1140177722_u32,
            4074052095_u32,
            668550556_u32,
            3214352940_u32,
            367459370_u32,
            261225585_u32,
            2610173221_u32,
            4209349473_u32,
            3468074219_u32,
            3265815641_u32,
            314222801_u32,
            3066103646_u32,
            3808782860_u32,
            282218597_u32,
            3406013506_u32,
            3773591054_u32,
            379116347_u32,
            1285071038_u32,
            846784868_u32,
            2669647154_u32,
            3771962079_u32,
            3550491691_u32,
            2305946142_u32,
            453669953_u32,
            1268987020_u32,
            3317592352_u32,
            3279303384_u32,
            3744833421_u32,
            2610507566_u32,
            3859509063_u32,
            266596637_u32,
            3847019092_u32,
            517658769_u32,
            3462560207_u32,
            3443424879_u32,
            370717030_u32,
            4247526661_u32,
            2224018117_u32,
            4143653529_u32,
            4112773975_u32,
            2788324899_u32,
            2477274417_u32,
            1456262402_u32,
            2901442914_u32,
            1517677493_u32,
            1846949527_u32,
            2295493580_u32,
            3734397586_u32,
            2176403920_u32,
            1280348187_u32,
            1908823572_u32,
            3871786941_u32,
            846861322_u32,
            1172426758_u32,
            3287448474_u32,
            3383383037_u32,
            1655181056_u32,
            3139813346_u32,
            901632758_u32,
            1897031941_u32,
            2986607138_u32,
            3066810236_u32,
            3447102507_u32,
            1393639104_u32,
            373351379_u32,
            950779232_u32,
            625454576_u32,
            3124240540_u32,
            4148612726_u32,
            2007998917_u32,
            544563296_u32,
            2244738638_u32,
            2330496472_u32,
            2058025392_u32,
            1291430526_u32,
            424198748_u32,
            50039436_u32,
            29584100_u32,
            3605783033_u32,
            2429876329_u32,
            2791104160_u32,
            1057563949_u32,
            3255363231_u32,
            3075367218_u32,
            3463963227_u32,
            1469046755_u32,
            985887462_u32,
        ],
    ]

    })
}

/// The static, initialised exactly once.
pub static S_Init_19: std::sync::OnceLock<S_Init_19_SyncCell<[[u32; 256]; 4]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn S_Init_19_get() -> &'static [[u32; 256]; 4] {
    &S_Init_19.get_or_init(|| unsafe { __static_init_S_Init_19() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn S_Init_19_get_mut() -> &'static mut [[u32; 256]; 4] {
    let cell = S_Init_19.get_or_init(|| unsafe { __static_init_S_Init_19() });
    &mut (*(cell as *const S_Init_19_SyncCell<[[u32; 256]; 4]> as *mut S_Init_19_SyncCell<[[u32; 256]; 4]>)).0
}
pub type anon_83 = u32;
pub const anon_83_SA: anon_83 = 1732584193;
pub const anon_83_SB: anon_83 = 4023233417;
pub const anon_83_SC: anon_83 = 2562383102;
pub const anon_83_SD: anon_83 = 271733878;
pub const anon_83_SE: anon_83 = 3285377520;
pub const anon_83_K1: anon_83 = 1518500249;
pub const anon_83_K2: anon_83 = 1859775393;
pub const anon_83_K3: anon_83 = 2400959708;
pub const anon_83_K4: anon_83 = 3395469782;
pub const anon_83_SRC_BLOCK_SIZE: anon_83 = 64;
pub const anon_83_PROC_BLOCK_SIZE: anon_83 = 320;
#[repr(C)]
#[derive(Copy, Clone)]
pub union SHAEngine_SHADigest {
    pub Long: [u32; 5],
    pub Char: [u8; 20],
}
impl Default for SHAEngine_SHADigest {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct SHAEngine {
    IsCached: bool,
    FinalResult: SHAEngine_SHADigest,
    Acc: SHAEngine_SHADigest,
    Length: i32,
    PartialCount: i32,
    Partial: [c_char; 64],
}
impl SHAEngine {
pub unsafe fn Init(this: *mut Self) {
    if this.is_null() {
        return;
    }
    unsafe {
        (*this).IsCached = false;
        (*this).Length = 0;
        (*this).PartialCount = 0;
        (*this).Acc.Long[0] = anon_83_SA;
        (*this).Acc.Long[1] = anon_83_SB;
        (*this).Acc.Long[2] = anon_83_SC;
        (*this).Acc.Long[3] = anon_83_SD;
        (*this).Acc.Long[4] = anon_83_SE;
    }
}

pub unsafe fn Digest_Size() -> i32 {
        return ((::std::mem::size_of::<SHAEngine_SHADigest>()) as i32);
    }
unsafe fn Get_Constant(this: *const Self, mut index: i32) -> i32 {
        if ((index) < (20)) {
            return (anon_83_K1 as i32);
        }
        if ((index) < (40)) {
            return (anon_83_K2 as i32);
        }
        if ((index) < (60)) {
            return (anon_83_K3 as i32);
        }
        return (anon_83_K4 as i32);
    }
unsafe fn Function1(this: *const Self, mut X: i32, mut Y: i32, mut Z: i32) -> i32 {
        return ((Z) ^ ((X) & ((Y) ^ (Z))));
    }
unsafe fn Function2(this: *const Self, mut X: i32, mut Y: i32, mut Z: i32) -> i32 {
        return (((X) ^ (Y)) ^ (Z));
    }
unsafe fn Function3(this: *const Self, mut X: i32, mut Y: i32, mut Z: i32) -> i32 {
        return (((X) & (Y)) | ((Z) & ((X) | (Y))));
    }
unsafe fn Function4(this: *const Self, mut X: i32, mut Y: i32, mut Z: i32) -> i32 {
        return (((X) ^ (Y)) ^ (Z));
    }
unsafe fn Do_Function(
        this: *const Self,
        mut index: i32,
        mut X: i32,
        mut Y: i32,
        mut Z: i32,
    ) -> i32 {
        if ((index) < (20)) {
            return (unsafe { SHAEngine::Function1(this, X, Y, Z) });
        }
        if ((index) < (40)) {
            return (unsafe { SHAEngine::Function2(this, X, Y, Z) });
        }
        if ((index) < (60)) {
            return (unsafe { SHAEngine::Function3(this, X, Y, Z) });
        }
        return (unsafe { SHAEngine::Function4(this, X, Y, Z) });
    }
unsafe fn Process_Partial(this: *mut Self, mut data: *mut *const c_void, mut length: *mut i32) {
        if ((*length) == (0)) || ((*data).is_null()) {
            return;
        }
        if (((*this).PartialCount) == (0))
            && (((*length) as u32) >= (anon_83_SRC_BLOCK_SIZE as u32))
        {
            return;
        }
        let mut add_count: i32 = (if ((((*length) as i32) as u32)
            < ((anon_83_SRC_BLOCK_SIZE as u32).wrapping_sub(((*this).PartialCount as u32))))
        {
            (((*length) as i32) as u32)
        } else {
            ((anon_83_SRC_BLOCK_SIZE as u32).wrapping_sub(((*this).PartialCount as u32)))
        } as i32);
        {
            let mut __tmp_0 = {
                ((&mut (*this).Partial[((*this).PartialCount) as usize] as *mut c_char)
                    as *mut c_void)
            };
            let mut __tmp_1 = { (add_count as usize) };
            if __tmp_1 != 0 {
                ::std::ptr::copy_nonoverlapping((*data), __tmp_0, __tmp_1)
            }
            __tmp_0
        };
        (*data) = ((*data).offset((add_count) as isize) as *const c_void);
        (*this).PartialCount += add_count;
        (*length) -= add_count;
        if (((*this).PartialCount as u32) == (anon_83_SRC_BLOCK_SIZE as u32)) {
            (unsafe {
                let _source: *const c_void = ((&mut (*this).Partial[(0) as usize]
                    as *mut c_char)
                    as *const c_void);
                let _acc: *mut SHAEngine_SHADigest = &mut (*this).Acc;
                SHAEngine::Process_Block((this).cast_const(), _source, _acc)
            });
            (*this).Length += (anon_83_SRC_BLOCK_SIZE as i32);
            (*this).PartialCount = 0;
        }
    }
pub unsafe fn Hash(this: *mut Self, mut data: *const c_void, mut length: i32) {
        (*this).IsCached = false;
        (unsafe { SHAEngine::Process_Partial(this, &mut data, &mut length) });
        if ((length) == (0)) {
            return;
        }
        let mut blocks: i32 =
            (((length as u32).wrapping_div((anon_83_SRC_BLOCK_SIZE as u32))) as i32);
        let mut source: *const i32 = (data as *const i32);
        {
            let mut bcount: i32 = 0;
            'loop_: while ((bcount) < (blocks)) {
                'for_body: {
                    (unsafe {
                        let _acc: *mut SHAEngine_SHADigest = &mut (*this).Acc;
                        SHAEngine::Process_Block(
                            (this).cast_const(),
                            (source as *const c_void),
                            _acc,
                        )
                    });
                    (*this).Length += (anon_83_SRC_BLOCK_SIZE as i32);
                    source = (source).wrapping_add(
                        ((anon_83_SRC_BLOCK_SIZE as usize)
                            .wrapping_div((::std::mem::size_of::<i32>() as usize))
                            as usize) as usize,
                    );
                    length -= (anon_83_SRC_BLOCK_SIZE as i32);
                }
                bcount.postfix_inc();
            }
        }
        data = (source as *const c_void);
        (unsafe { SHAEngine::Process_Partial(this, &mut data, &mut length) });
    }
pub unsafe fn Result(this: *mut Self, mut result: *mut c_void) -> i32 {
        if (*this).IsCached {
            {
                let mut __tmp_2 = {
                    ((&(*this).FinalResult as *const SHAEngine_SHADigest) as *const c_void)
                };
                if ::std::mem::size_of::<SHAEngine_SHADigest>() != 0 {
                    ::std::ptr::copy_nonoverlapping(
                        __tmp_2,
                        result,
                        ::std::mem::size_of::<SHAEngine_SHADigest>(),
                    )
                }
                result
            };
        }
        let mut length: i32 = (((*this).Length) + ((*this).PartialCount));
        let mut partialcount: i32 = (*this).PartialCount;
        let mut partial: [c_char; 64] = [(0 as c_char); 64];
        {
            let mut __tmp_3 = { (partial.as_mut_ptr() as *mut c_void) };
            let mut __tmp_4 = { ((*this).Partial.as_ptr() as *const c_void) };
            if ::std::mem::size_of::<[c_char; 64]>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    __tmp_4,
                    __tmp_3,
                    ::std::mem::size_of::<[c_char; 64]>(),
                )
            }
            __tmp_3
        };
        partial[(partialcount) as usize] = (-128 as c_char);
        let mut acc: SHAEngine_SHADigest = (*this).Acc;
        if (((anon_83_SRC_BLOCK_SIZE as u32).wrapping_sub((partialcount as u32))) < (9_u32)) {
            if ((((partialcount) + (1)) as u32) < (anon_83_SRC_BLOCK_SIZE as u32)) {
                {
                    let mut __tmp_5 = {
                        ((&mut partial[((partialcount) + (1)) as usize] as *mut c_char)
                            as *mut c_void)
                    };
                    let mut byte_0 = __tmp_5 as *mut u8;
                    for offset in 0..(((anon_83_SRC_BLOCK_SIZE as u32)
                        .wrapping_sub((((partialcount) + (1)) as u32)))
                        as usize)
                    {
                        *byte_0.offset(offset as isize) = (('\0' as c_char) as i32) as u8;
                    }
                    __tmp_5
                };
            }
            (unsafe {
                SHAEngine::Process_Block(
                    this,
                    ((&mut partial[(0) as usize] as *mut c_char) as *const c_void),
                    &mut acc,
                )
            });
            partialcount = 0;
        } else {
            partialcount.postfix_inc();
        }
        {
            let mut __tmp_6 = {
                ((&mut partial[(partialcount) as usize] as *mut c_char)
                    as *mut c_void)
            };
            let mut byte_0 = __tmp_6 as *mut u8;
            for offset in
                0..(((anon_83_SRC_BLOCK_SIZE as u32).wrapping_sub((partialcount as u32))) as usize)
            {
                *byte_0.offset(offset as isize) = (('\0' as c_char) as i32) as u8;
            }
            __tmp_6
        };
        (*((&mut partial[((anon_83_SRC_BLOCK_SIZE as u32).wrapping_sub(4_u32)) as usize]
            as *mut c_char) as *mut i32)) =
            (((((((((length) * (8)) >> (24)) as i64) & (255_i64))
                | (((((length) * (8)) >> (8)) as i64) & (65280_i64)))
                | (((((length) * (8)) << (8)) as i64) & (16711680_i64)))
                | (((((length) * (8)) << (24)) as i64) & (4278190080_i64))) as i32);
        (unsafe {
            SHAEngine::Process_Block(
                this,
                ((&mut partial[(0) as usize] as *mut c_char) as *const c_void),
                &mut acc,
            )
        });
        {
            let mut __tmp_7 = {
                (((&(*this).FinalResult as *const SHAEngine_SHADigest) as *mut c_char)
                    as *mut c_void)
            };
            let mut __tmp_8 = { ((&mut acc as *mut SHAEngine_SHADigest) as *const c_void) };
            if ::std::mem::size_of::<SHAEngine_SHADigest>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    __tmp_8,
                    __tmp_7,
                    ::std::mem::size_of::<SHAEngine_SHADigest>(),
                )
            }
            __tmp_7
        };
        {
            let mut index: i32 = 0;
            'loop_: while ((index as usize)
                < ((::std::mem::size_of::<SHAEngine_SHADigest>() as usize)
                    .wrapping_div((::std::mem::size_of::<i32>() as usize))))
            {
                'for_body: {
                    (*this).FinalResult.Long[(index) as usize] = byte_swap_32((*this).FinalResult.Long[(index) as usize]);
                }
                index.postfix_inc();
            }
        }
        (*(&raw const (*this).IsCached).cast_mut()) = true;
        {
            let mut __tmp_9 =
                { ((&(*this).FinalResult as *const SHAEngine_SHADigest) as *const c_void) };
            if ::std::mem::size_of::<SHAEngine_SHADigest>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    __tmp_9,
                    result,
                    ::std::mem::size_of::<SHAEngine_SHADigest>(),
                )
            }
            result
        };
        return ((::std::mem::size_of::<SHAEngine_SHADigest>()) as i32);
    }
unsafe fn Process_Block(
        this: *const Self,
        mut source: *const c_void,
        acc: *mut SHAEngine_SHADigest,
    ) {
        let mut block: [u32; 80] = [0_u32; 80];
        let mut data: *const i32 = (source as *const i32);
        let mut index: i32 = 0_i32;
        index = 0;
        'loop_: while ((index as usize)
            < ((anon_83_SRC_BLOCK_SIZE as usize)
                .wrapping_div((::std::mem::size_of::<i32>() as usize))))
        {
            'for_body: {
                block[(index) as usize] = block_word(data as *const u8, index);
            }
            index.postfix_inc();
        }
        index = (((anon_83_SRC_BLOCK_SIZE as usize)
            .wrapping_div((::std::mem::size_of::<i32>() as usize))) as i32);
        'loop_: while ((index as usize)
            < ((anon_83_PROC_BLOCK_SIZE as usize)
                .wrapping_div((::std::mem::size_of::<i32>() as usize))))
        {
            'for_body: {
                block[(index) as usize] = (unsafe {
                    _rotl_sha(
                        ((((block[((index) - (3)) as usize]) ^ (block[((index) - (8)) as usize]))
                            ^ (block[((index) - (14)) as usize]))
                            ^ (block[((index) - (16)) as usize])),
                        1,
                    )
                });
            }
            index.postfix_inc();
        }
        let mut alt: SHAEngine_SHADigest = (*acc);
        index = 0;
        'loop_: while ((index as usize)
            < ((anon_83_PROC_BLOCK_SIZE as usize)
                .wrapping_div((::std::mem::size_of::<i32>() as usize))))
        {
            'for_body: {
                let mut temp: i32 = ((((((unsafe { _rotl_sha(alt.Long[(0) as usize], 5) })
                    .wrapping_add(
                        ((unsafe {
                            let _X: i32 = (alt.Long[(1) as usize] as i32);
                            let _Y: i32 = (alt.Long[(2) as usize] as i32);
                            let _Z: i32 = (alt.Long[(3) as usize] as i32);
                            SHAEngine::Do_Function(this, index, _X, _Y, _Z)
                        }) as u32),
                    ))
                .wrapping_add(alt.Long[(4) as usize]))
                .wrapping_add((block[(index) as usize] as u32)))
                .wrapping_add(((unsafe { SHAEngine::Get_Constant(this, index) }) as u32)))
                    as i32);
                alt.Long[(4) as usize] = alt.Long[(3) as usize];
                alt.Long[(3) as usize] = alt.Long[(2) as usize];
                alt.Long[(2) as usize] = (unsafe { _rotl_sha(alt.Long[(1) as usize], 30) });
                alt.Long[(1) as usize] = alt.Long[(0) as usize];
                alt.Long[(0) as usize] = (temp as u32);
            }
            index.postfix_inc();
        }
        (*acc).Long[(0) as usize] =
            ((*acc).Long[(0) as usize]).wrapping_add(alt.Long[(0) as usize]);
        (*acc).Long[(1) as usize] =
            ((*acc).Long[(1) as usize]).wrapping_add(alt.Long[(1) as usize]);
        (*acc).Long[(2) as usize] =
            ((*acc).Long[(2) as usize]).wrapping_add(alt.Long[(2) as usize]);
        (*acc).Long[(3) as usize] =
            ((*acc).Long[(3) as usize]).wrapping_add(alt.Long[(3) as usize]);
        (*acc).Long[(4) as usize] =
            ((*acc).Long[(4) as usize]).wrapping_add(alt.Long[(4) as usize]);
    }
}
impl Default for SHAEngine {
    fn default() -> Self {
        unsafe {
            {
                let mut __v: SHAEngine = std::mem::zeroed();
                
                __v
            }
        }
    }
}

pub unsafe fn _rotl_sha(mut X: u32, mut n: i32) -> u32 {
    return ((X << (n)) | (X >> (((::std::mem::size_of::<u32>() * 8) as i32 - (n)) as u32)));
}

impl RandomStraw {
pub unsafe fn Reset(this: *mut Self) {
        (*this).SeedBits = 0;
        (*this).Current = 0;
        {
            let mut __tmp_0 = { ((*this).Random.as_mut_ptr() as *mut c_void) };
            let mut byte_0 = __tmp_0 as *mut u8;
            for offset in 0..::std::mem::size_of::<[RandomClass; 32]>() {
                *byte_0.offset(offset as isize) = (('\0' as c_char) as i32) as u8;
            }
            __tmp_0
        };
    }
pub unsafe fn Seed_Bits_Needed(this: *const Self) -> i32 {
        let mut total: i32 =
            (((::std::mem::size_of::<[RandomClass; 32]>() as usize).wrapping_mul(8_usize)) as i32);
        if (((*this).SeedBits) < (total)) {
            return ((total) - ((*this).SeedBits));
        }
        return (0);
    }
pub unsafe fn Seed_Bit(this: *mut Self, mut seed: i32) {
        let mut ptr: *mut c_char = ((&mut (*this).Random[(0) as usize] as *mut RandomClass)
            as *mut RandomClass as *mut c_char)
            .offset(
                (((((*this).SeedBits) / (8)) as usize)
                    .wrapping_rem((::std::mem::size_of::<[RandomClass; 32]>() as usize)))
                    as isize,
            );
        let mut frac: c_char = (((1) << (((*this).SeedBits) & ((8) - (1)))) as c_char);
        if (((seed) & (1)) != 0) {
            (*ptr) = (((*ptr) as i32) ^ (frac as i32)) as c_char;
        }
        (*this).SeedBits.postfix_inc();
        if (((*this).SeedBits as usize)
            == ((::std::mem::size_of::<[RandomClass; 32]>() as usize).wrapping_mul(8_usize)))
        {
            (unsafe { RandomStraw::Scramble_Seed(this) });
        }
    }
pub unsafe fn Seed_Byte(this: *mut Self, mut seed: c_char) {
        {
            let mut index: i32 = 0;
            'loop_: while ((index) < (8)) {
                'for_body: {
                    (unsafe { RandomStraw::Seed_Bit(this, (seed as i32)) });
                    seed = ((seed as i32) >> 1) as c_char;
                }
                index.postfix_inc();
            }
        }
    }
pub unsafe fn Seed_Short(this: *mut Self, mut seed: i16) {
        {
            let mut index: i32 = 0;
            'loop_: while ((index as usize)
                < ((::std::mem::size_of::<i16>() as usize).wrapping_mul(8_usize)))
            {
                'for_body: {
                    (unsafe { RandomStraw::Seed_Bit(this, (seed as i32)) });
                    seed = ((seed as i32) >> 1) as i16;
                }
                index.postfix_inc();
            }
        }
    }
pub unsafe fn Seed_Long(this: *mut Self, mut seed: i32) {
        {
            let mut index: i32 = 0;
            'loop_: while ((index as usize)
                < ((::std::mem::size_of::<i32>() as usize).wrapping_mul(8_usize)))
            {
                'for_body: {
                    (unsafe { RandomStraw::Seed_Bit(this, seed) });
                    seed >>= 1;
                }
                index.postfix_inc();
            }
        }
    }
pub unsafe fn Scramble_Seed(this: *mut Self) {
        let mut sha: SHAEngine = std::mem::zeroed();
        {
            let mut index: i32 = 0;
            'loop_: while ((index as usize) < (::std::mem::size_of::<[RandomClass; 32]>())) {
                'for_body: {
                    let mut digest: [c_char; 20] = [(0 as c_char); 20];
                    (unsafe {
                        let _data: *const c_void = ((&mut (*this).Random[(0) as usize]
                            as *mut RandomClass)
                            as *const c_void);
                        let _length: i32 = (::std::mem::size_of::<[RandomClass; 32]>() as i32);
                        SHAEngine::Hash(&raw mut sha, _data, _length)
                    });
                    (unsafe {
                        SHAEngine::Result(
                            &raw mut sha,
                            (digest.as_mut_ptr() as *mut c_void),
                        )
                    });
                    let mut tocopy: i32 = (if ((::std::mem::size_of::<[c_char; 20]>())
                        < ((::std::mem::size_of::<[RandomClass; 32]>() as usize)
                            .wrapping_sub((index as usize))))
                    {
                        ::std::mem::size_of::<[c_char; 20]>()
                    } else {
                        ((::std::mem::size_of::<[RandomClass; 32]>() as usize)
                            .wrapping_sub((index as usize)))
                    } as i32);
                    {
                        let mut __tmp_1 = {
                            (((&mut (*this).Random[(0) as usize] as *mut RandomClass)
                                as *mut RandomClass
                                as *mut c_char)
                                .offset((index) as isize)
                                as *mut c_void)
                        };
                        let mut __tmp_2 = { (digest.as_mut_ptr() as *const c_void) };
                        let mut __tmp_3 = { (tocopy as usize) };
                        if __tmp_3 != 0 {
                            ::std::ptr::copy_nonoverlapping(__tmp_2, __tmp_1, __tmp_3)
                        }
                        __tmp_1
                    };
                }
                index.postfix_inc();
            }
        }
    }
pub unsafe fn Get(&mut self, mut source: *mut c_void, mut slen: i32) -> i32 {
        let chain: *mut Straw = unsafe { std::ptr::from_mut(self).cast::<Straw>() };
        
        if ((source).is_null()) || ((slen) < (1)) {
            return (unsafe { Straw::Get(&mut *chain, source, slen) });
        }
        let mut total: i32 = 0;
        'loop_: while ((slen) > (0)) {
            (*(source as *mut c_char)) = ((unsafe {
                RandomClass::to_i32(&raw mut self.Random[(self.Current.postfix_inc()) as usize])
            }) as c_char);
            self.Current = (((self.Current as usize).wrapping_rem(
                (((::std::mem::size_of::<[RandomClass; 32]>() as usize)
                    .wrapping_div((::std::mem::size_of::<RandomClass>() as usize)))
                    as usize),
            )) as i32);
            source = ((source as *mut c_char)
                .offset((::std::mem::size_of::<c_char>()) as isize)
                as *mut c_void);
            slen.postfix_dec();
            total.postfix_inc();
        }
        return (total);
    }
}

/// Which implementation a Straw segment actually runs. Generated from
/// the derived types present in this closure; variant 0 is the base,
/// which is what a zero-initialised segment gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum StrawKind {
    Straw = 0,
    PKStraw = 1,
    Source = 2,
    BlowStraw = 3,
}
impl Default for StrawKind {
    fn default() -> Self {
        StrawKind::Straw
    }
}

/// Virtual dispatch for `Straw::Get` through the chain.
/// Generated -- do not edit by hand.
#[allow(unused_variables)]
pub unsafe fn straw_dispatch_Get(p: *mut Straw, source: *mut c_void, length: i32) -> i32 {
    unsafe {
        match (*p).Kind {
            StrawKind::Straw => Straw::Get(&mut *(p as *mut Straw), source, length),
            StrawKind::PKStraw => PKStraw::Get_shim(&mut *(p as *mut PKStraw), source, length),
            StrawKind::Source => crate::source_get(p, source, length),
            StrawKind::BlowStraw => BlowStraw::Get(&mut *(p as *mut BlowStraw), source, length),
        }
    }
}

pub unsafe fn __cpp2rust_init_globals() {
    *_modulus_shift_60_get();
    *_reciprical_high_digit_61_get();
    *_reciprical_low_digit_62_get();
    *_modulus_sub_precision_63_get();
    *_modulus_bit_count_64_get();
    *_scratch_modulus_65_get();
    *_double_staging_number_66_get();
    *_mod_quotient_67_get();
    *_mod_divisor_68_get();
    *primeTable_0_get();
    *P_Init_18_get();
    *S_Init_19_get();
}

impl PKStraw {
    /// The dispatcher's entry into the derived `Get`.
    pub unsafe fn Get_shim(this: &mut Self, source: *mut c_void, length: i32) -> i32 {
        PKStraw::Get(this, source, length)
    }
}

impl PKStraw {
    /// `~PKStraw`: frees the blowfish engine the first `Key` call allocated.
    pub unsafe fn destroy_shim(this: &mut Self) {
        if !(this.BF.BF).is_null() {
            drop(Box::from_raw(this.BF.BF));
            this.BF.BF = std::ptr::null_mut();
        }
    }
}

impl RandomStraw {
    /// Borrow the shuffled seed buffer, which is what `Get` serves.
    pub unsafe fn random_access(this: *const Self) -> *const std::ffi::c_char {
        (*this).Random.as_ptr().cast::<std::ffi::c_char>()
    }
}
