use bytes::Bytes;
use freya::prelude::*;
use freya::router::RouterContext;
use oneclient_core::snowball::skins::{self, SkinChange, SkinResult};
use oneclient_mc::{MojangCape, SkinVariant};
use uuid::Uuid;

use crate::components::{
    Button, Icon, IconType, OverlayPopup, PlayerModel, ScrollArea, Segment, SegmentedControl,
    Spinner, TextInput, dropped_skin,
};
use crate::hooks::{
    SkinCard, loaded_image, refresh_skins, settled_or_loading, try_default_account,
    use_cached_image, use_current_account, use_minecraft_look, use_skin_library,
};
use crate::i18n::{t, tf};
use crate::launcher::off_ui;
use crate::routes::Route;
use crate::theme::{PAGE_PADDING_PX, colors, rounded, text_size};
use crate::ui::border_all_color;

const STAGE_WIDTH_PX: f32 = 268.;
const CARD_WIDTH_PX: f32 = 128.;
const CARD_HEIGHT_PX: f32 = 176.;
const CARD_GAP_PX: f32 = 12.;
const CAPE_WIDTH_PX: f32 = 50.;
const DIALOG_WIDTH_PX: f32 = 440.;

/// Every skin the player keeps, shared with the wardrobe inside the game
#[derive(PartialEq)]
pub struct Skins;

#[derive(Clone, Copy, PartialEq)]
struct Work {
    busy: State<bool>,
    problem: State<Option<String>>,
}

impl Work {
    /// One change at a time. What went wrong is said on the page
    fn run<T: Send + 'static>(
        self,
        look: bool,
        change: impl Future<Output = SkinResult<T>> + Send + 'static,
        done: impl FnOnce(T) + 'static,
    ) {
        let Self {
            mut busy,
            mut problem,
        } = self;
        if *busy.peek() {
            return;
        }
        busy.set(true);
        problem.set_if_modified(None);
        spawn(async move {
            match off_ui(change).await {
                Ok(value) => {
                    refresh_skins(look).await;
                    done(value);
                }
                Err(err) => problem.set(Some(err.to_string())),
            }
            busy.set(false);
        });
    }
}

impl Component for Skins {
    fn render(&self) -> impl IntoElement {
        let account = try_default_account(&use_current_account())
            .filter(|account| account.is_microsoft())
            .map(|account| account.id);
        let library = use_skin_library();
        let look_query = use_minecraft_look(account);
        let look = settled_or_loading(&look_query).flatten();
        let cards = settled_or_loading(&library);

        let work = Work {
            busy: use_state(|| false),
            problem: use_state(|| None),
        };
        let mut chosen = use_state(|| None::<String>);
        let mut adding = use_state(|| false);

        // A picture dropped on the window lands here
        let mut dropped = dropped_skin();
        use_side_effect(move || {
            let Some(path) = dropped.read().clone() else {
                return;
            };
            dropped.set(None);
            work.run(
                false,
                async move { skins::add_from_file(&path).await },
                move |skin| chosen.set(Some(skin.id)),
            );
        });

        let worn = look
            .as_ref()
            .and_then(skins::worn_skin)
            .and_then(|skin| skins::texture_hash(&skin.url));
        let worn_cape = look.as_ref().and_then(|look| {
            look.capes
                .iter()
                .find(|cape| cape.state.eq_ignore_ascii_case("ACTIVE"))
                .cloned()
        });
        let capes = look.map(|look| look.capes).unwrap_or_default();

        let list = cards.clone().unwrap_or_default();
        let is_worn = |card: &SkinCard| worn.is_some() && card.skin.texture == worn;
        let shown = chosen
            .read()
            .as_ref()
            .and_then(|id| list.iter().find(|card| card.skin.id == *id))
            .or_else(|| list.iter().find(|card| is_worn(card)))
            .or_else(|| list.first())
            .cloned();
        let shown_id = shown.as_ref().map(|card| card.skin.id.clone());

        let count = match list.len() {
            0 => t("oneclient.app.skins.count.none").to_string(),
            1 => t("oneclient.app.skins.count.one").to_string(),
            many => tf("oneclient.app.skins.count.other", &[&many]),
        };

        let shelf = match cards {
            None if library.read().state().is_loading() => centered(Spinner::new(24.)),
            _ if list.is_empty() => centered(empty(adding)),
            _ => ScrollArea::new()
                .height(Size::fill())
                .padding(Gaps::new_all(16.))
                .spacing(22.)
                .child(
                    rect()
                        .horizontal()
                        .width(Size::fill())
                        .content(Content::wrap_spacing(CARD_GAP_PX))
                        .spacing(CARD_GAP_PX)
                        .children(list.iter().map(|card| {
                            let id = card.skin.id.clone();
                            ShelfCard {
                                card: card.clone(),
                                worn: is_worn(card),
                                chosen: shown_id.as_ref() == Some(&card.skin.id),
                                on_choose: EventHandler::new(move |()| {
                                    chosen.set(Some(id.clone()));
                                }),
                                key: DiffKey::None,
                            }
                            .key(&card.skin.id)
                            .into_element()
                        })),
                )
                .append_children(
                    account
                        .filter(|_| !capes.is_empty())
                        .map(|account| cape_row(account, capes, worn_cape.as_ref(), work)),
                )
                .into_element(),
        };

        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .spacing(16.)
            .padding(Gaps::new(
                6.,
                PAGE_PADDING_PX,
                PAGE_PADDING_PX,
                PAGE_PADDING_PX,
            ))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .spacing(2.)
                            .child(
                                label()
                                    .text(t("oneclient.app.skins.title"))
                                    .font_size(text_size(26.))
                                    .font_weight(FontWeight::BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(
                                label()
                                    .text(count)
                                    .font_size(text_size(14.))
                                    .color(colors::fg_secondary()),
                            ),
                    )
                    .child(
                        Button::new()
                            .secondary()
                            .icon()
                            .tooltip(t("oneclient.app.skins.folder"))
                            .on_press(|_| {
                                if let Ok(library) = skins::library() {
                                    crate::platform::open_path(&library.dir().to_string_lossy());
                                }
                            })
                            .child(Icon::new(IconType::Folder).size(16.)),
                    )
                    .child(
                        Button::new()
                            .primary()
                            .on_press(move |_| adding.set(true))
                            .text(t("oneclient.app.skins.add")),
                    ),
            )
            .maybe_child(work.problem.read().clone().map(|text| notice(text, true)))
            .maybe_child(
                look_query
                    .read()
                    .state()
                    .err()
                    .filter(|_| work.problem.read().is_none())
                    .map(|err| notice(err.to_string(), true)),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .content(Content::Flex)
                    .spacing(16.)
                    .child(Stage {
                        worn: shown.as_ref().is_some_and(is_worn),
                        card: shown,
                        cape: worn_cape.map(|cape| cape.url),
                        account,
                        work,
                    })
                    .child(
                        rect()
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .corner_radius(rounded(16.))
                            .background(colors::glass())
                            .border(border_all_color(1., colors::glass_rim()))
                            .overflow(Overflow::Clip)
                            .child(shelf),
                    ),
            )
            .maybe_child(adding().then(|| {
                AddSkin {
                    on_close: EventHandler::new(move |added: Option<String>| {
                        if added.is_some() {
                            chosen.set(added);
                        }
                        adding.set(false);
                    }),
                }
                .into_element()
            }))
    }
}

fn centered(child: impl IntoElement) -> Element {
    rect()
        .width(Size::fill())
        .height(Size::fill())
        .center()
        .child(child)
        .into_element()
}

fn notice(text: String, bad: bool) -> Element {
    rect()
        .width(Size::fill())
        .padding(Gaps::new_symmetric(11., 16.))
        .corner_radius(rounded(12.))
        .background(colors::glass())
        .border(border_all_color(1., colors::glass_rim()))
        .child(label().text(text).font_size(text_size(13.5)).color(if bad {
            colors::danger()
        } else {
            colors::fg_primary()
        }))
        .into_element()
}

fn empty(mut adding: State<bool>) -> impl IntoElement {
    rect()
        .vertical()
        .max_width(Size::px(360.))
        .cross_align(Alignment::Center)
        .spacing(14.)
        .child(
            label()
                .text(t("oneclient.app.skins.empty"))
                .text_align(TextAlign::Center)
                .font_size(text_size(14.))
                .color(colors::fg_secondary()),
        )
        .child(
            Button::new()
                .secondary()
                .on_press(move |_| adding.set(true))
                .text(t("oneclient.app.skins.add")),
        )
}

#[derive(PartialEq)]
struct ShelfCard {
    card: SkinCard,
    worn: bool,
    chosen: bool,
    on_choose: EventHandler<()>,
    key: DiffKey,
}

impl KeyExt for ShelfCard {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for ShelfCard {
    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }

    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);
        let choose = self.on_choose.clone();
        let skin = &self.card.skin;

        let rim = if self.chosen || focus().is_focused() {
            colors::brand()
        } else {
            Color::TRANSPARENT
        };
        let background = if self.chosen || *hovering.read() {
            colors::ghost_overlay_hover()
        } else {
            colors::ghost_overlay()
        };

        rect()
            .vertical()
            .width(Size::px(CARD_WIDTH_PX))
            .height(Size::px(CARD_HEIGHT_PX))
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .padding(Gaps::new(10., 8., 10., 8.))
            .spacing(6.)
            .corner_radius(rounded(12.))
            .background(background)
            .border(border_all_color(1.5, rim))
            .a11y_id(a11y_id)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(skin.name.clone())
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovering.set_if_modified(true))
            .on_pointer_leave(move |_| hovering.set_if_modified(false))
            .on_press(move |_| choose.call(()))
            .child(
                rect().width(Size::fill()).height(Size::flex(1.0)).child(
                    PlayerModel::new("")
                        .skin(Some(worn_picture(&self.card)))
                        .draggable(false),
                ),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(5.)
                    .maybe_child(skin.favourite.then(|| {
                        Icon::new(IconType::StarFilled)
                            .size(11.)
                            .color(colors::brand())
                    }))
                    .child(
                        label()
                            .text(skin.name.clone())
                            .font_size(text_size(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .max_lines(1)
                            .text_overflow(TextOverflow::Ellipsis)
                            .max_width(Size::px(CARD_WIDTH_PX - 32.))
                            .color(colors::fg_primary()),
                    ),
            )
            .maybe_child(self.worn.then(|| {
                label()
                    .text(t("oneclient.app.skins.wearing"))
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary())
            }))
    }
}

fn worn_picture(card: &SkinCard) -> (Bytes, bool) {
    (card.picture.clone(), card.skin.variant == SkinVariant::Slim)
}

/// The skin being looked at, turnable, with everything that can be done to it
#[derive(PartialEq)]
struct Stage {
    card: Option<SkinCard>,
    worn: bool,
    cape: Option<String>,
    account: Option<Uuid>,
    work: Work,
}

impl Component for Stage {
    fn render(&self) -> impl IntoElement {
        let cape_query = use_cached_image(self.cape.clone(), 512);
        let cape = loaded_image(self.cape.as_deref(), &cape_query).map(|(_, bytes)| bytes);
        let work = self.work;
        let busy = *work.busy.read();

        let slim = self
            .card
            .as_ref()
            .is_some_and(|card| card.skin.variant == SkinVariant::Slim);
        let mut arms = use_state(|| slim);
        let mut naming = use_state(|| None::<String>);
        let id = self.card.as_ref().map(|card| card.skin.id.clone());
        let mut known = use_state(|| (id.clone(), slim));
        if *known.peek() != (id.clone(), slim) {
            known.set((id.clone(), slim));
            arms.set_if_modified(slim);
            naming.set_if_modified(None);
        }
        use_side_effect(move || {
            let slim = *arms.read();
            let (id, saved) = known.peek().clone();
            let Some(id) = id.filter(|_| slim != saved) else {
                return;
            };
            let change = SkinChange {
                variant: Some(if slim {
                    SkinVariant::Slim
                } else {
                    SkinVariant::Classic
                }),
                ..Default::default()
            };
            work.run(
                false,
                async move { skins::library()?.change(&id, change).await },
                |_| {},
            );
        });

        let pane = rect()
            .vertical()
            .width(Size::px(STAGE_WIDTH_PX))
            .height(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(12.)
            .padding(Gaps::new_all(16.))
            .corner_radius(rounded(16.))
            .background(colors::glass())
            .border(border_all_color(1., colors::glass_rim()));

        let Some(card) = self.card.clone() else {
            return pane.main_align(Alignment::Center).child(
                Icon::new(IconType::Shirt)
                    .size(36.)
                    .color(colors::fg_secondary()),
            );
        };

        let id = card.skin.id.clone();
        let star_id = id.clone();
        let remove_id = id.clone();
        let favourite = card.skin.favourite;
        let name = card.skin.name.clone();

        pane.child(
            rect().width(Size::fill()).height(Size::flex(1.0)).child(
                PlayerModel::new("")
                    .skin(Some(worn_picture(&card)))
                    .cape(cape),
            ),
        )
        .child(match &*naming.read() {
            None => title(name, naming).into_element(),
            Some(_) => Rename {
                id: id.clone(),
                naming,
                work,
            }
            .into_element(),
        })
        .child(
            SegmentedControl::new(arms)
                .disabled(busy)
                .equal_width(96.)
                .segment(Segment::new(false).label(t("oneclient.app.skins.arms.classic")))
                .segment(Segment::new(true).label(t("oneclient.app.skins.arms.slim"))),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .spacing(8.)
                .child(
                    rect().width(Size::flex(1.0)).child(match self.account {
                        Some(account) => Button::new()
                            .primary()
                            .width(Size::fill())
                            .enabled(!busy && !self.worn)
                            .on_press(move |_| {
                                let id = id.clone();
                                work.run(
                                    true,
                                    async move {
                                        let state = crate::launcher::state()
                                            .map_err(|_| skins::SkinError::Unreachable)?;
                                        skins::equip(&state, account, &id).await
                                    },
                                    |_| {},
                                );
                            })
                            .text(if self.worn {
                                t("oneclient.app.skins.wearing")
                            } else {
                                t("oneclient.app.skins.wear")
                            }),
                        None => Button::new()
                            .primary()
                            .width(Size::fill())
                            .on_press(|_| {
                                let _ = RouterContext::get().push(Route::SettingsAccounts {});
                            })
                            .text(t("oneclient.app.skins.sign_in")),
                    }),
                )
                .child(
                    Button::new()
                        .secondary()
                        .icon()
                        .enabled(!busy)
                        .tooltip(if favourite {
                            t("oneclient.app.skins.unfavourite")
                        } else {
                            t("oneclient.app.skins.favourite")
                        })
                        .on_press(move |_| {
                            let id = star_id.clone();
                            let change = SkinChange {
                                favourite: Some(!favourite),
                                ..Default::default()
                            };
                            work.run(
                                false,
                                async move { skins::library()?.change(&id, change).await },
                                |_| {},
                            );
                        })
                        .child(
                            Icon::new(if favourite {
                                IconType::StarFilled
                            } else {
                                IconType::Star01
                            })
                            .size(16.),
                        ),
                )
                .child(Delete {
                    id: remove_id,
                    work,
                }),
        )
    }
}

fn title(name: String, mut naming: State<Option<String>>) -> impl IntoElement {
    let current = name.clone();
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(4.)
        .child(
            label()
                .text(name)
                .font_size(text_size(16.))
                .font_weight(FontWeight::SEMI_BOLD)
                .max_lines(1)
                .text_overflow(TextOverflow::Ellipsis)
                .max_width(Size::px(STAGE_WIDTH_PX - 74.))
                .color(colors::fg_strong()),
        )
        .child(
            Button::new()
                .ghost()
                .small()
                .icon()
                .tooltip(t("oneclient.app.skins.rename"))
                .on_press(move |_| naming.set(Some(current.clone())))
                .child(Icon::new(IconType::Pencil01).size(13.)),
        )
}

#[derive(PartialEq)]
struct Rename {
    id: String,
    naming: State<Option<String>>,
    work: Work,
}

impl Component for Rename {
    fn render(&self) -> impl IntoElement {
        let mut naming = self.naming;
        let draft = use_state(|| naming.peek().clone().unwrap_or_default());
        let work = self.work;
        let id = self.id.clone();
        let save = move || {
            let id = id.clone();
            let change = SkinChange {
                name: Some(draft.peek().clone()),
                ..Default::default()
            };
            work.run(
                false,
                async move { skins::library()?.change(&id, change).await },
                move |_| naming.set(None),
            );
        };
        let press = save.clone();

        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(6.)
            .child(
                rect().width(Size::flex(1.0)).child(
                    TextInput::new(draft)
                        .compact()
                        .auto_focus(true)
                        .on_submit(move |_| save()),
                ),
            )
            .child(
                Button::new()
                    .secondary()
                    .icon()
                    .tooltip(t("oneclient.app.skins.rename.save"))
                    .on_press(move |_| press())
                    .child(Icon::new(IconType::Check).size(15.)),
            )
    }
}

/// Asks once more by changing itself, as a deleted skin can't be brought back
#[derive(PartialEq)]
struct Delete {
    id: String,
    work: Work,
}

impl Component for Delete {
    fn render(&self) -> impl IntoElement {
        let mut asked = use_state(|| None::<String>);
        let sure = asked.read().as_ref() == Some(&self.id);
        let (id, work) = (self.id.clone(), self.work);

        let button = Button::new()
            .icon()
            .enabled(!*work.busy.read())
            .tooltip(if sure {
                t("oneclient.app.skins.delete.sure")
            } else {
                t("oneclient.app.skins.delete")
            })
            .on_press(move |_| {
                if !sure {
                    asked.set(Some(id.clone()));
                    return;
                }
                let id = id.clone();
                work.run(
                    false,
                    async move { skins::library()?.remove(&id).await },
                    |()| {},
                );
            })
            .child(Icon::new(IconType::Trash01).size(16.));
        if sure {
            button.danger()
        } else {
            button.secondary()
        }
    }
}

fn cape_row(
    account: Uuid,
    capes: Vec<MojangCape>,
    worn: Option<&MojangCape>,
    work: Work,
) -> Element {
    let wear = move |cape: Option<String>| {
        work.run(
            true,
            async move {
                let state = crate::launcher::state().map_err(|_| skins::SkinError::Unreachable)?;
                skins::wear_cape(&state, account, cape.as_deref()).await
            },
            |_| {},
        );
    };

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(10.)
        .child(
            label()
                .text(t("oneclient.app.skins.capes"))
                .font_size(text_size(15.))
                .font_weight(FontWeight::SEMI_BOLD)
                .color(colors::fg_strong()),
        )
        .child(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::wrap_spacing(CARD_GAP_PX))
                .spacing(CARD_GAP_PX)
                .child(CapeCard {
                    name: t("oneclient.app.skins.capes.none").to_string(),
                    url: None,
                    worn: worn.is_none(),
                    on_choose: EventHandler::new(move |()| wear(None)),
                })
                .children(capes.into_iter().map(|cape| {
                    let id = cape.id.clone();
                    CapeCard {
                        worn: worn.is_some_and(|worn| worn.id == cape.id),
                        name: cape.alias,
                        url: Some(cape.url),
                        on_choose: EventHandler::new(move |()| wear(Some(id.clone()))),
                    }
                    .into_element()
                })),
        )
        .into_element()
}

#[derive(PartialEq)]
struct CapeCard {
    name: String,
    url: Option<String>,
    worn: bool,
    on_choose: EventHandler<()>,
}

impl Component for CapeCard {
    fn render(&self) -> impl IntoElement {
        let query = use_cached_image(self.url.clone(), 512);
        let picture = loaded_image(self.url.as_deref(), &query).map(|(_, bytes)| bytes);
        let choose = self.on_choose.clone();
        let worn = self.worn;

        rect()
            .vertical()
            .width(Size::px(CARD_WIDTH_PX - 24.))
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new_all(10.))
            .corner_radius(rounded(12.))
            .background(colors::ghost_overlay())
            .border(border_all_color(
                1.5,
                if worn {
                    colors::brand()
                } else {
                    Color::TRANSPARENT
                },
            ))
            .cursor(CursorIcon::Pointer)
            .a11y_focusable(true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.name.clone())
            .on_press(move |_| {
                if !worn {
                    choose.call(());
                }
            })
            .child(
                rect()
                    .width(Size::px(CAPE_WIDTH_PX))
                    .height(Size::px(CAPE_WIDTH_PX * 1.6))
                    .center()
                    .child(match picture {
                        Some(picture) => crate::components::cape_front(picture),
                        None => Icon::new(IconType::X)
                            .size(18.)
                            .color(colors::fg_secondary())
                            .into_element(),
                    }),
            )
            .child(
                label()
                    .text(self.name.clone())
                    .font_size(text_size(12.5))
                    .max_lines(1)
                    .text_overflow(TextOverflow::Ellipsis)
                    .color(colors::fg_primary()),
            )
    }
}

#[derive(PartialEq)]
struct AddSkin {
    on_close: EventHandler<Option<String>>,
}

impl Component for AddSkin {
    fn render(&self) -> impl IntoElement {
        let source = use_state(String::new);
        let work = Work {
            busy: use_state(|| false),
            problem: use_state(|| None),
        };
        let busy = *work.busy.read();

        let scrim = self.on_close.clone();
        let cancel = self.on_close.clone();
        let added = self.on_close.clone();
        let picked = self.on_close.clone();
        let find = move || {
            let text = source.peek().trim().to_string();
            if text.is_empty() {
                return;
            }
            let added = added.clone();
            work.run(
                false,
                async move {
                    let state =
                        crate::launcher::state().map_err(|_| skins::SkinError::Unreachable)?;
                    if text.contains("://") {
                        skins::add_from_link(&state, &text).await
                    } else {
                        skins::add_from_player(&state, &text).await
                    }
                },
                move |skin| added.call(Some(skin.id)),
            );
        };
        let submit = find.clone();

        OverlayPopup::new()
            .on_close(move |()| scrim.call(None))
            .child(
                rect()
                    .width(Size::window_percent(100.))
                    .height(Size::window_percent(100.))
                    .center()
                    .child(
                        rect()
                            .vertical()
                            .width(Size::px(DIALOG_WIDTH_PX))
                            .max_width(Size::window_percent(92.))
                            .spacing(14.)
                            .padding(Gaps::new_all(20.))
                            .corner_radius(rounded(16.))
                            .background(colors::page_elevated())
                            .border(border_all_color(1., colors::component_border()))
                            .child(
                                label()
                                    .text(t("oneclient.app.skins.add"))
                                    .font_size(text_size(18.))
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .color(colors::fg_strong()),
                            )
                            .child(
                                label()
                                    .text(t("oneclient.app.skins.add.body"))
                                    .font_size(text_size(13.5))
                                    .color(colors::fg_secondary()),
                            )
                            .child(
                                TextInput::new(source)
                                    .auto_focus(true)
                                    .enabled(!busy)
                                    .placeholder(t("oneclient.app.skins.add.placeholder"))
                                    .on_submit(move |_| submit()),
                            )
                            .maybe_child(work.problem.read().clone().map(|reason| {
                                label()
                                    .text(reason)
                                    .font_size(text_size(12.5))
                                    .color(colors::danger())
                            }))
                            .child(
                                rect()
                                    .horizontal()
                                    .width(Size::fill())
                                    .content(Content::Flex)
                                    .cross_align(Alignment::Center)
                                    .spacing(8.)
                                    .child(
                                        Button::new()
                                            .secondary()
                                            .enabled(!busy)
                                            .on_press(move |_| {
                                                let picked = picked.clone();
                                                spawn(async move {
                                                    let Some(file) = rfd::AsyncFileDialog::new()
                                                        .set_title(t(
                                                            "oneclient.app.skins.add.file",
                                                        ))
                                                        .add_filter("PNG", &["png"])
                                                        .pick_file()
                                                        .await
                                                    else {
                                                        return;
                                                    };
                                                    let path = file.path().to_path_buf();
                                                    work.run(
                                                        false,
                                                        async move {
                                                            skins::add_from_file(&path).await
                                                        },
                                                        move |skin| picked.call(Some(skin.id)),
                                                    );
                                                });
                                            })
                                            .text(t("oneclient.app.skins.add.file")),
                                    )
                                    .child(rect().width(Size::flex(1.0)))
                                    .child(
                                        Button::new()
                                            .secondary()
                                            .on_press(move |_| cancel.call(None))
                                            .text(t("oneclient.app.chat.report.cancel")),
                                    )
                                    .child(
                                        Button::new()
                                            .primary()
                                            .enabled(!busy)
                                            .on_press(move |_| find())
                                            .text(t("oneclient.app.skins.add.confirm")),
                                    ),
                            ),
                    ),
            )
    }
}
