// Imports
use crate::RnAppWindow;
use adw::prelude::*;
use gtk4::{
    Button, CompositeTemplate, ListBox, MenuButton, Popover, SpinButton, ToggleButton, Widget,
    glib, glib::clone, subclass::prelude::*,
};
use rnote_engine::pens::pensconfig::CodeBlockConfig;
use rnote_engine::strokes::codeblock::CodeLanguage;
use rnote_engine::strokes::textstroke::TextStyle;

mod imp {
    use super::*;

    #[derive(Default, Debug, CompositeTemplate)]
    #[template(resource = "/com/github/flxzt/rnote/ui/penssidebar/codeblockpage.ui")]
    pub(crate) struct RnCodeBlockPage {
        #[template_child]
        pub(crate) language_menubutton: TemplateChild<MenuButton>,
        #[template_child]
        pub(crate) language_popover: TemplateChild<Popover>,
        #[template_child]
        pub(crate) language_popover_close_button: TemplateChild<Button>,
        #[template_child]
        pub(crate) language_listbox: TemplateChild<ListBox>,
        #[template_child]
        pub(crate) font_size_spinbutton: TemplateChild<SpinButton>,
        #[template_child]
        pub(crate) line_numbers_togglebutton: TemplateChild<ToggleButton>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnCodeBlockPage {
        const NAME: &'static str = "RnCodeBlockPage";
        type Type = super::RnCodeBlockPage;
        type ParentType = Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for RnCodeBlockPage {
        fn constructed(&self) {
            self.parent_constructed();

            for language in CodeLanguage::ALL {
                let row = adw::ActionRow::builder().title(language.name()).build();
                self.language_listbox.append(&row);
            }
        }

        fn dispose(&self) {
            self.dispose_template();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RnCodeBlockPage {}
}

glib::wrapper! {
    pub(crate) struct RnCodeBlockPage(ObjectSubclass<imp::RnCodeBlockPage>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for RnCodeBlockPage {
    fn default() -> Self {
        Self::new()
    }
}

impl RnCodeBlockPage {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    pub(crate) fn language_menubutton(&self) -> MenuButton {
        self.imp().language_menubutton.get()
    }

    fn set_language(&self, language: CodeLanguage) {
        let imp = self.imp();
        let index = CodeLanguage::ALL.iter().position(|&l| l == language);

        if let Some(row) = index.and_then(|i| imp.language_listbox.row_at_index(i as i32)) {
            imp.language_listbox.select_row(Some(&row));
        }
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();
        let language_popover = imp.language_popover.get();

        imp.language_popover_close_button.connect_clicked(clone!(
            #[weak]
            language_popover,
            move |_| {
                language_popover.popdown();
            }
        ));

        // Language
        imp.language_listbox.connect_row_selected(clone!(
            #[weak]
            appwindow,
            move |_, row| {
                let Some(&language) = row.and_then(|r| CodeLanguage::ALL.get(r.index() as usize))
                else {
                    return;
                };
                change_config(&appwindow, |config| {
                    let changed = config.code_block.language != language;
                    config.code_block.language = language;
                    changed
                });
            }
        ));

        // Font size
        imp.font_size_spinbutton.set_increments(1.0, 5.0);
        imp.font_size_spinbutton
            .set_range(TextStyle::FONT_SIZE_MIN, TextStyle::FONT_SIZE_MAX);
        // set value after the range!
        imp.font_size_spinbutton
            .set_value(CodeBlockConfig::FONT_SIZE_DEFAULT);

        imp.font_size_spinbutton.connect_value_changed(clone!(
            #[weak]
            appwindow,
            move |spinbutton| {
                let font_size = spinbutton.value();
                change_config(&appwindow, |config| {
                    let changed = config.font_size != font_size;
                    config.font_size = font_size;
                    changed
                });
            }
        ));

        // Line numbers
        imp.line_numbers_togglebutton.connect_active_notify(clone!(
            #[weak]
            appwindow,
            move |togglebutton| {
                let line_numbers = togglebutton.is_active();
                change_config(&appwindow, |config| {
                    let changed = config.code_block.line_numbers != line_numbers;
                    config.code_block.line_numbers = line_numbers;
                    changed
                });
            }
        ));
    }

    pub(crate) fn refresh_ui(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();

        let codeblock_config = appwindow
            .engine_config()
            .read()
            .pens_config
            .codeblock_config
            .clone();

        self.set_language(codeblock_config.code_block.language);
        imp.font_size_spinbutton
            .set_value(codeblock_config.font_size);
        imp.line_numbers_togglebutton
            .set_active(codeblock_config.code_block.line_numbers);
    }
}

/// Change the config and apply it to the code block that is being edited.
///
/// `modify_func` returns whether the config changed. It does not when the widgets are only refreshed from it.
fn change_config<F>(appwindow: &RnAppWindow, modify_func: F)
where
    F: FnOnce(&mut CodeBlockConfig) -> bool,
{
    let changed = modify_func(
        &mut appwindow
            .engine_config()
            .write()
            .pens_config
            .codeblock_config,
    );
    if !changed {
        return;
    }
    let Some(canvas) = appwindow.active_tab_canvas() else {
        return;
    };
    let widget_flags = canvas.engine_mut().code_block_apply_config();
    appwindow.handle_widget_flags(widget_flags, &canvas);
}
