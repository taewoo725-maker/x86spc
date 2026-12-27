//! 상태 저장·불러오기: 같은 코드로 쓰고 읽는다. 칸을 차례대로 방문하므로 판이 바뀌면 [`VERSION`] 을 올린다.

/// 상태 파일 판
pub const VERSION: u32 = 2;

pub trait Visit {
    /// 저장이면 `b` 를 내보내고, 불러오기면 `b` 를 채운다
    fn bytes(&mut self, b: &mut [u8]);
}

pub trait Item {
    fn item(&mut self, v: &mut dyn Visit);
}

macro_rules! ints {
    ($($t:ty),*) => { $(impl Item for $t {
        fn item(&mut self, v: &mut dyn Visit) {
            let mut b = self.to_le_bytes();
            v.bytes(&mut b);
            *self = <$t>::from_le_bytes(b);
        }
    })* };
}
ints!(u16, u32, u64, i16, i32, i64);

impl Item for u8 {
    fn item(&mut self, v: &mut dyn Visit) {
        v.bytes(core::slice::from_mut(self));
    }
}
impl Item for bool {
    fn item(&mut self, v: &mut dyn Visit) {
        let mut b = u8::from(*self);
        b.item(v);
        *self = b != 0;
    }
}
impl Item for usize {
    fn item(&mut self, v: &mut dyn Visit) {
        let mut n = *self as u32;
        n.item(v);
        *self = n as usize;
    }
}
impl<T: Item, const N: usize> Item for [T; N] {
    fn item(&mut self, v: &mut dyn Visit) {
        for x in self {
            x.item(v);
        }
    }
}

/// `items!(v; self.a, self.b)` — 차례로 방문
#[macro_export]
macro_rules! items {
    ($v:ident; $($e:expr),+ $(,)?) => {{
        use $crate::state::Item as _;
        $($e.item($v);)+
    }};
}
