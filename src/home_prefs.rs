#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomePrefs {
    pub cards: bool,
    pub style: usize,
    pub clear_lens: bool,
    pub ring: usize,
    pub power_right: bool,
    pub power_size: f32,
    pub timer: bool,
    pub options: bool,
    pub actions: bool,
    pub protocol: bool,
    pub flags: bool,
    pub row_height: f32,
    pub favorites_first: bool,
    pub wide: bool,
    pub fold_groups: bool,
    pub sidebar_right: bool,
    pub start_tab: usize,
    pub start_section: usize,
    pub wide_settings: bool,
}

impl Default for HomePrefs {
    fn default() -> Self {
        Self {
            cards: false,
            style: 5,
            clear_lens: false,
            ring: 0,
            power_right: false,
            power_size: 160.0,
            timer: true,
            options: true,
            actions: true,
            protocol: true,
            flags: true,
            row_height: 54.0,
            favorites_first: true,
            wide: true,
            fold_groups: false,
            sidebar_right: false,
            start_tab: 0,
            start_section: 0,
            wide_settings: false,
        }
    }
}

impl HomePrefs {
    pub fn normalize(&mut self) {
        if self.style > 5 {
            self.style = 4;
        }
        if self.start_tab > 2 {
            self.start_tab = 0;
        }
        self.ring = self.ring.min(2);
        self.start_section = self.start_section.min(9);
        self.power_size = self.power_size.clamp(104.0, 186.0);
        self.row_height = self.row_height.clamp(46.0, 76.0);
    }

    pub fn reset_home(&mut self) {
        *self = Self {
            sidebar_right: self.sidebar_right,
            start_tab: self.start_tab,
            start_section: self.start_section,
            wide_settings: self.wide_settings,
            ..Self::default()
        };
    }
}
