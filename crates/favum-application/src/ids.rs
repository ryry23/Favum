macro_rules! define_id {
    ($($name:ident),+ $(,)?) => {
        $(
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
            pub struct $name(u64);

            impl $name {
                pub const fn new(value: u64) -> Self {
                    Self(value)
                }

                pub const fn get(self) -> u64 {
                    self.0
                }

                pub const fn next(self) -> Self {
                    Self(self.0.wrapping_add(1))
                }
            }
        )+
    };
}

define_id!(Generation, Epoch, VisitId, PreviewId, OpenId);

impl Epoch {
    pub const fn following(generation: Generation) -> Self {
        Self(generation.get())
    }
}
