//! Shared UI kit (design-system components) used by both consoles.

pub mod avatar;
pub mod button;
pub mod calendar;
pub mod calendar_marks;
pub mod card;
pub mod copy;
pub mod dialog;
pub mod drawer;
pub mod feedback;
pub mod filter;
pub mod form;
pub mod icon;
pub mod list_footer;
pub mod menu;
pub mod page;
pub mod paging;
pub mod stat;
pub mod stepper;
pub mod table;
pub mod table_select;

pub use avatar::{Avatar, AvatarItem, AvatarSize, AvatarStack, Presence};
pub use button::{button_class, Button, ButtonSize, ButtonType, ButtonVariant, IconButton};
pub use calendar::{
    bar_tone_classes, CalendarBar, CalendarCell, CalendarGrid, CalendarPeriod, CalendarPerson,
    LegendItem,
};
pub use calendar_marks::DayMark;
pub use card::{Card, CardActions, Chip, StatusPill, StatusTone};
pub use copy::{copy_text, CopyField, CopyState};
pub use dialog::{Dialog, DialogFooter, DialogPanel};
pub use drawer::{Drawer, DrawerFooter, DrawerSection, DrawerSubmit};
pub use feedback::{EmptyState, Skeleton, SkeletonKind, Toast, ToastRegion, Toasts};
pub use filter::{AppliedFilter, FilterBar, SearchInput};
pub use form::{
    field_id, DateField, InputKind, PasswordField, RadioCardGroup, RadioCardOption, SelectField,
    SelectOption, TextAreaField, TextField, Toggle,
};
pub use icon::{Icon, IconName};
pub use list_footer::{LoadMoreFooter, Pagination};
pub use menu::{KebabMenu, MenuButton, MenuItem, SplitButton};
pub use page::{use_active_tab, PageActions, PageHeader, Tab, Tabs};
pub use paging::{Page, Paging};
pub use stat::{DeltaTone, HubCard, StatCard};
pub use stepper::{keep_shell_inert, FullScreenForm, FullScreenLayer, StepState, Stepper};
pub use table::{
    Align, Column, DataTable, PersonCell, RowActions, SortDirection, SortState, TableEmpty,
    TableLoading,
};
pub use table_select::{BulkActionBar, SelectAllState, Selection};
