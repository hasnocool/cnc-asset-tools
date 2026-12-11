use std::ffi::{c_char, c_void};
#[repr(C)]

pub struct Straw {
    pub ChainTo: *mut Straw,
    pub ChainFrom: *mut Straw,
        /// Dispatch tag: which implementation actually backs this segment.
    pub Kind: StrawKind,
    /// A source straw's `SourceState`; null for every other segment.
    pub Source: *mut c_void,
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
    }}
pub type anon_0 = u32;
pub const anon_0_MAX_KEY_LENGTH: anon_0 = 56;
pub type anon_1 = u32;
pub const anon_1_ROUNDS: anon_1 = 16;
pub const anon_1_BYTES_PER_BLOCK: anon_1 = 8;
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

    /// Dispatch tag (base prefix): which implementation actually backs this segment.
    pub Kind: StrawKind,
    /// A source straw's `SourceState`; null for every other segment.
    pub Source: *mut c_void,

    BF: *mut BlowfishEngine,
    Buffer: [c_char; 8],
    Counter: i32,
    Control: BlowStraw_CryptControl,
}
impl BlowStraw {    pub unsafe fn get_from_shim(this: *mut Self, next: *mut Self) {
        let chain: &mut Straw = unsafe { &mut *this.cast::<Straw>() };
        let other: *mut Straw = if next.is_null() {
            std::ptr::null_mut()
        } else {
            next.cast::<Straw>()
        };
        Straw::Get_From_3(chain, other)
    }
    pub unsafe fn get_from_base_shim(this: *mut Self, next: *mut Straw) {
        let chain: &mut Straw = unsafe { &mut *this.cast::<Straw>() };
        Straw::Get_From_3(chain, next)
    }
    pub unsafe fn Get_shim(this: &mut Self, source: *mut c_void, slen: i32) -> i32 {
        Self::Get(this, source, slen)
    }
    pub unsafe fn key_shim(this: &mut Self, key: *const c_void, length: i32) {
        Self::Key(this, key, length)
    }
    pub unsafe fn destroy_shim(this: &mut Self) {
        Self::__destruct(this)
    }
    unsafe fn __destruct(this: &mut Self) {
        if !((*this).BF).is_null() {
            drop(Box::from_raw((*this).BF));
            (*this).BF = std::ptr::null_mut();
        }
    }

pub unsafe fn construct(this: *mut Self, mut control: BlowStraw_CryptControl) {
        (&raw mut (*this).Kind).write(StrawKind::BlowStraw);
        (&raw mut (*this).BF).write(std::ptr::null_mut());
        (&raw mut (*this).Buffer).write([(0 as c_char); 8]);
        (&raw mut (*this).Counter).write(0);
        (&raw mut (*this).Control).write(control);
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
unsafe fn Get(&mut self, mut source: *mut c_void, mut slen: i32) -> i32 {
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
                    let mut __tmp_5 = {
                        ((&mut self.Buffer[((::std::mem::size_of::<[c_char; 8]>() as usize)
                            .wrapping_sub((self.Counter as usize)))]
                            as *mut c_char) as *const c_void)
                    };
                    let mut __tmp_6 = { (sublen as usize) };
                    if __tmp_6 != 0 {
                        ::std::ptr::copy_nonoverlapping(__tmp_5, source, __tmp_6)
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
                    let mut __tmp_7 = {
                        ((&mut self.Buffer[((::std::mem::size_of::<[c_char; 8]>() as usize)
                            .wrapping_sub((incount as usize)))]
                            as *mut c_char) as *mut c_void)
                    };
                    let mut __tmp_8 = { (self.Buffer.as_mut_ptr() as *const c_void) };
                    let mut __tmp_9 = { (incount as usize) };
                    if __tmp_9 != 0 {
                        ::std::ptr::copy_nonoverlapping(__tmp_8, __tmp_7, __tmp_9)
                    }
                    __tmp_7
                };
            }
            self.Counter = incount;
        }
        return (total);
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct anon_4 {
    pub C3: u8,
    pub C2: u8,
    pub C1: u8,
    pub C0: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub union Int {
    pub Long: u32,
    pub Char: anon_4,
}
impl Default for Int {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
impl BlowfishEngine {
pub unsafe fn Submit_Key(this: *mut Self, mut key: *const c_void, mut length: i32) {
        assert!(((length) <= (anon_0_MAX_KEY_LENGTH as i32)));
        {
            let mut __tmp_0 = { ((*this).P_Encrypt.as_mut_ptr() as *mut c_void) };
            if ::std::mem::size_of::<[u32; 18]>() != 0 {
                ::std::ptr::copy_nonoverlapping(
                    ((*P_Init_2_get_mut()).as_ptr()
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
                    ((*P_Init_2_get_mut()).as_ptr()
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
                    ((*S_Init_3_get_mut()).as_ptr()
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
            'loop_: while ((index) < ((anon_1_ROUNDS as i32) + (2))) {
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
            (&mut (*this).P_Decrypt[((anon_1_ROUNDS as i32) + (1)) as usize] as *mut u32);
        {
            let mut p_index: i32 = 0;
            'loop_: while ((p_index) < ((anon_1_ROUNDS as i32) + (2))) {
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
                        'loop__2: while ((ss_index) < ((((127) * (2)) + (1)) + (1))) {
                            'for_body_2: {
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
            let mut blocks: i32 = ((length) / (anon_1_BYTES_PER_BLOCK as i32));
            {
                let mut index: i32 = 0;
                'loop_: while ((index) < (blocks)) {
                    'for_body: {
                        (unsafe {
                            let _ptable: *const u32 = ((*this).P_Encrypt.as_mut_ptr()).cast_const();
                            BlowfishEngine::Process_Block(this, plaintext, cyphertext, _ptable)
                        });
                        plaintext = ((plaintext as *mut c_char)
                            .offset((anon_1_BYTES_PER_BLOCK as i32) as isize)
                            as *const c_void);
                        cyphertext = ((cyphertext as *mut c_char)
                            .offset((anon_1_BYTES_PER_BLOCK as i32) as isize)
                            as *mut c_void);
                    }
                    index.postfix_inc();
                }
            }
            let mut encrypted: i32 = ((blocks) * (anon_1_BYTES_PER_BLOCK as i32));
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
            let mut blocks: i32 = ((length) / (anon_1_BYTES_PER_BLOCK as i32));
            {
                let mut index: i32 = 0;
                'loop_: while ((index) < (blocks)) {
                    'for_body: {
                        (unsafe {
                            let _ptable: *const u32 = ((*this).P_Decrypt.as_mut_ptr()).cast_const();
                            BlowfishEngine::Process_Block(this, cyphertext, plaintext, _ptable)
                        });
                        cyphertext = ((cyphertext as *mut c_char)
                            .offset((anon_1_BYTES_PER_BLOCK as i32) as isize)
                            as *const c_void);
                        plaintext = ((plaintext as *mut c_char)
                            .offset((anon_1_BYTES_PER_BLOCK as i32) as isize)
                            as *mut c_void);
                    }
                    index.postfix_inc();
                }
            }
            let mut encrypted: i32 = ((blocks) * (anon_1_BYTES_PER_BLOCK as i32));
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
            'loop_: while ((index) < ((anon_1_ROUNDS as i32) / (2))) {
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
            'loop_: while ((index) < (anon_1_ROUNDS as i32)) {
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
        (*left) = ((r.Long) ^ ((*this).P_Encrypt[((anon_1_ROUNDS as i32) + (1)) as usize]));
        (*right) = ((l.Long) ^ ((*this).P_Encrypt[(anon_1_ROUNDS) as usize]));
    }
}

/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct P_Init_2_SyncCell<T>(T);
impl<T> std::ops::Deref for P_Init_2_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for P_Init_2_SyncCell<T> {}
unsafe impl<T> Send for P_Init_2_SyncCell<T> {}

unsafe fn __static_init_P_Init_2() -> P_Init_2_SyncCell<[u32; 18]> {
    P_Init_2_SyncCell(unsafe { 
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
pub static P_Init_2: std::sync::OnceLock<P_Init_2_SyncCell<[u32; 18]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn P_Init_2_get() -> &'static [u32; 18] {
    &P_Init_2.get_or_init(|| unsafe { __static_init_P_Init_2() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn P_Init_2_get_mut() -> &'static mut [u32; 18] {
    let cell = P_Init_2.get_or_init(|| unsafe { __static_init_P_Init_2() });
    &mut (*(cell as *const P_Init_2_SyncCell<[u32; 18]> as *mut P_Init_2_SyncCell<[u32; 18]>)).0
}
/// `Send + Sync` wrapper for a lowered C++ static's value. See
/// `fix_static_lazy_cells`.
#[allow(non_camel_case_types)]
struct S_Init_3_SyncCell<T>(T);
impl<T> std::ops::Deref for S_Init_3_SyncCell<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
unsafe impl<T> Sync for S_Init_3_SyncCell<T> {}
unsafe impl<T> Send for S_Init_3_SyncCell<T> {}

unsafe fn __static_init_S_Init_3() -> S_Init_3_SyncCell<[[u32; 256]; 4]> {
    S_Init_3_SyncCell(unsafe { 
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
pub static S_Init_3: std::sync::OnceLock<S_Init_3_SyncCell<[[u32; 256]; 4]>> = std::sync::OnceLock::new();

/// Accessor: hands out `&T` so every read site keeps its shape.
#[allow(non_snake_case)]
pub unsafe fn S_Init_3_get() -> &'static [[u32; 256]; 4] {
    &S_Init_3.get_or_init(|| unsafe { __static_init_S_Init_3() }).0
}

/// `&mut` accessor for the sites cpp2rust lowered through
/// `LazyCell::force_mut`. See the note on the cast in
/// `fix_static_lazy_cells`.
#[allow(non_snake_case)]
pub unsafe fn S_Init_3_get_mut() -> &'static mut [[u32; 256]; 4] {
    let cell = S_Init_3.get_or_init(|| unsafe { __static_init_S_Init_3() });
    &mut (*(cell as *const S_Init_3_SyncCell<[[u32; 256]; 4]> as *mut S_Init_3_SyncCell<[[u32; 256]; 4]>)).0
}

/// Which implementation a Straw segment actually runs. Generated from
/// the derived types present in this closure; variant 0 is the base,
/// which is what a zero-initialised segment gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)]
pub enum StrawKind {
    Straw = 0,
    BlowStraw = 1,
    Source = 2,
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
            StrawKind::BlowStraw => BlowStraw::Get_shim(&mut *(p as *mut BlowStraw), source, length),
            StrawKind::Source => crate::source_get(p, source, length),
        }
    }
}

pub unsafe fn __cpp2rust_init_globals() {
    *P_Init_2_get();
    *S_Init_3_get();
}
