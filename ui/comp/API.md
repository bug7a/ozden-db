# The components of this copy

Made by `_make-standalone.sh` of js-components from the sources in `_sources.txt`: do not edit it, run the script
again. For each component: its params (a param left out takes its default), the functions of the object it
returns, its style packages (`styleName`) and the functions of the component that its header names. The
examples and the details are in the header of its source (`comp/<name>.js` of js-components).

## SmartButton

`comp/smart-button.js` v26.12

Params:

- `key: "0"`
- `styleName: "ozden"`: the template (SmartButton.styles): "ozden" (the default) ... "ozden4", "pill", "outlined", "ozdenDark" ... "ozden4Dark", "light" (ozden2), "dark" (ozden2Dark), "minimal", "minimalDark", "minimalDanger", "minimalDangerDark"
- `tone: ""`: a color of the kit (SmartButton.tones): "white", "cyan", "orange", "yellow", "green", "blue", "cyanDark"..., "ink" / "inkDark" (minimal). "": the gray of the template. setTone()
- `width: "auto"`: an icon button (labelText: "") is a square
- `height: 44`: "auto": as high as its padding and content (an icon on top of a text is "auto")
- `labelText: "Button"`: "": an icon button
- `allowHtml: 0`: 1: labelText is HTML (only for your own texts)
- `iconFile: ""`: "": no icon (Ex: "../comp/smart-button/alert-black.png")
- `iconPosition: "left"`: "left", "top"
- `enabled: 1`: 0: gray, can not be pressed (set later with setEnabled)
- `ariaLabel: ""`: "": labelText is read. An icon button needs it (Ex: "Delete")
- `waiting: 0`: 1: it waits (set later with setWaiting)
- `waitingType: "clock"`: "clock" (the default wait) or "dots"
- `animated: 1`: 1: pressed it gets smaller and darker (style.press). setAnimated()
- `ripple: 0`: 1: a wave from the pressed point (it works with animated: 0 too). setRipple()
- `ask: ""`: "Click again to delete.": two clicks (the first one asks with an orange button and this text in a bubble). setAsk()
- `onBeforeClick: null`: function (self): false stops the press, with no ask either
- `onClick: function (self)`: Not called while waiting
- `onWaitingEnd: function (self)`: The wait ended (setWaiting(0))
- `style: { layout, icon, label, box, hover, ask, focus, disabled, press, ripple, waiting }`: ozden (the default template)

Functions: `setLabelText(text)`, `setIcon(file)`, `setAnimated(value)`, `setRipple(value)`, `setEnabled(value)`, `cancelAsk()`, `setAsk(text)`, `press()`, `setStyle(style)`, `setTone(toneName)`, `setWaiting(value, delay = 0)`

Style packages: `ozden`, `ozden2`, `ozden3`, `ozden4`, `pill`, `outlined`, `ozdenDark`, `ozden2Dark`, `ozden3Dark`, `ozden4Dark`, `light`, `dark`, `minimal`, `minimalDark`, `minimalDanger`, `minimalDangerDark`

Of the component: `SmartButton.createClockSvg(clockStyle)`

## CheckBox

`comp/check-box.js` v26.12

Params:

- `key: "0"`
- `width: "auto"`
- `height: "auto"`
- `checked: 0`: 0, 1
- `enabled: 1`: 0, 1
- `labelText: ""`
- `allowHtml: 0`: 1: labelText is HTML (only for your own texts)
- `labelPosition: "right"`: "right", "left"
- `wrapLabel: 0`: 1: a long label wraps (the check box needs a width); 0: one line
- `animated: 0`: 1: the square grows a little under the mouse, the tick draws in (box.setAnimated(0/1))
- `onChange: function (self)`: self.checked
- `styleName: "light"`: "light" ("classic": its old name), "modern", "dark", "minimal", "minimalDark" or a name added to CheckBox.styles
- `style: { box, hoverBox, checkedBox, hoverCheckedBox, layout, mark, checkedMark, hoverMark, tick, label, disabled, focus }`: Light style package (default)

Functions: `setChecked(checked, silent = 0)`, `toggle()`, `setEnabled(enabled)`, `setLabelText(text)`, `refresh()`, `setAnimated(value)`

Style packages: `light`, `modern`, `dark`, `classic`, `minimal`, `minimalDark`

## SearchInput

`comp/search-input.js` v24.04

Params:

- `left: 0`
- `top: 0`
- `width: 300`
- `height: 50`
- `searchIconFile: "data:image/svg+xml;utf8," + encodeURIComponent…`
- `clearIconFile: "data:image/svg+xml;utf8," + encodeURIComponent…`
- `searchIconSize: 24`
- `searchIconLeft: 16`: px: the search icon from the left side of the box
- `searchIconGap: 8`: px: between the search icon and the text
- `clearIconRight: 16`: px: the clear icon from the right side of the box (more: the right end is for an object of the page)
- `textEndSpace: null`: px between the end of the text and the clear icon. null: 20 - searchIconSize (where it always was)
- `showClearIcon: 1`
- `clearIconMinTextWidth: 0`: px: the clear icon is not shown when the text beside it would be narrower (0: always shown)
- `textFadeWidth: 24`: px: a text longer than the box fades out over this width where it is cut (0: cut sharply)
- `clearOnEscape: 0`: 1: Escape clears the text (as the clear icon); in an empty field it goes on to the page
- `value: ""`: The text in the box: typing changes it. setValue(), getValue()
- `placeholder: "Search"`
- `color: "whitesmoke"`
- `textColor: "rgba(0, 0, 0, 0.8)"`
- `placeholderColor: ""`: "": the color of the browser. On a dark ground give a color like White(0.35).
- `searchIconOpacity: 1`
- `clearIconOpacity: 0.6`: The clear icon while it is shown
- `border: 0`
- `borderColor: "rgba(0, 0, 0, 0.1)"`
- `borderBottomStyle: "2px solid rgba(0, 0, 0, 0.06)"`
- `focusBorderColor: ""`: the edge while typing: 2 px of this color ("": it does not change)
- `focusBorderWidth: 2`: px of the edge while typing: 2 the edge and a 1 px line inside it, 1 only the edge
- `keyFocusColor: "#3D7A6B"`: with no focusBorderColor: a 2 px line when the keyboard (Tab), not a click, came to the field. "": none
- `round: 6`
- `fontSize: 20`
- `textOffsetY: 0`: px: the text up (-) or down (+) from the middle of the box (the ozden packages: -2)
- `clearIconOffsetY: 0`: px: the clear icon up (-) or down (+) from the middle of the box (the ozden packages: -1)
- `searchIconOffsetY: 0`: px: the search icon up (-) or down (+) from the middle of the box (light and dark: 1)
- `invertIconColor: 0`: 1: both icons are inverted (white icons for a dark field)
- `invertSearchIconColor: null`: null: invertIconColor. 0 / 1: only the search icon
- `invertClearIconColor: null`: null: invertIconColor. 0 / 1: only the clear icon
- `animated: 0`: 1: small hover / focus / clear motions. (box.setAnimated(0/1))
- `hoverRingColor: "rgba(0, 0, 0, 0.08)"`: animated: the thin line inside the border under the mouse
- `focusRingColor: "rgba(0, 0, 0, 0.16)"`: animated: the line while typing
- `onChange: function (self)`: The text changed (typed, pasted, cleared, setValue()): self.value, self.getSearchText() (lower case). Not at create time, not with setValue(value, 1)
- `onEnter: function (self)`: Enter, and the clear icon: self.getSearchText()
- `styleName: "ozden"`: "ozden", "ozdenDark", "original" (the look of these defaults), "light" ("classic": its old name), "dark", "minimal", "minimalDark" or a name added to SearchInput.styles
- `style: {}`: WHY: the look is in the flat params above; the packages are packages of params (see SearchInput.styles).

Functions: `setValue(value, silent = 0)`, `getValue()`, `getSearchText()`, `setPlaceholder(text)`, `focus()`, `setAnimated(value)`, `setClearIconRight(right)`

Style packages: `original`, `light`, `dark`, `ozden`, `ozdenDark`, `classic`, `minimal`, `minimalDark`

## ContextMenu

`comp/context-menu.js` v26.12

Params:

- `key: "0"`
- `items: []`: [{ text, key, iconFile, enabled, data, onClick }, "-", "Text"]
- `target: null`: An object (or a list of objects). The menu opens on it with the trigger. One object: the menu is removed with it.
- `trigger: "contextmenu"`: "contextmenu": Right click, "click": Left click
- `minWidth: 180`
- `maxWidth: 320`: Long texts are cut with "...". 0: No limit.
- `enabled: 1`
- `ariaLabel: "Menu"`
- `onClick: function (self, item, index)`: self.source: The object that opened the menu.
- `onOpen: function (self)`
- `onClose: function (self)`
- `onSideKey: function (self, direction)`: ArrowRight (1) / ArrowLeft (-1) that no submenu takes (MenuBar: the next menu)
- `parentMenu: null`: (inside) The menu of a submenu: it handles the keys and the clicks outside for it.
- `styleName: "light"`: "light" ("classic": its old name), "dark", "minimal", "minimalDark" or a name added to ContextMenu.styles
- `style: { menu, item, itemHover, confirm, disabled, icon, submenu, shortcut, separator }`: Light style package (default)

Functions: `setItems(items)`, `getItems()`, `getItemByKey(key)`, `setItemEnabled(key, enabled)`, `setItemChecked(key, checked)`, `openAt(x, y, source = null)`, `openWithEvent(event, source = null)`, `openBelow(obj)`, `close()`, `isOpen()`, `clickItem(index)`, `attachTo(obj, trigger)`, `detach(obj)`, `setEnabled(enabled)`, `closeSubmenu()`, `openBeside(rect)`, `hasActive()`, `activateFirst()`

Style packages: `light`, `dark`, `classic`, `minimal`, `minimalDark`

## Tooltip

`comp/tooltip.js` v26.12

Params:

- `target: null`
- `hintText: ""`
- `hintPosition: "top"`: "top", "left", "bottom", "right"
- `lbl_fontSize: 12`
- `lbl_spaceX: 8`
- `lbl_spaceY: 3`
- `lbl_color: "rgba(255, 255, 255, 0.90)"`
- `lbl_textColor: "rgba(0, 0, 0, 0.85)"`
- `lbl_round: 3`
- `lbl_border: 1`
- `lbl_borderColor: "rgba(0, 0, 0, 0.9)"`
- `lbl_arrow: 0`: px: the side of the arrow (0: no arrow)
- `content: null`: function (bubble): its own objects in the bubble, in place of hintText
- `trigger: "hover"`: "hover": it follows the mouse; "click": a popover (it stays, its content can be clicked)
- `look: null`: Tooltip.BUBBLE_LOOK keys over the lbl_ ones (Ex: { shadow, padding: [16, 14], contentGap })
- `styleName: ""`: a look of Tooltip.looks under look ("minimal", "minimalDark"). "": the lbl_ params
- `scale: null`: every size of the bubble multiplied (Ex: 1.5); null: basic.uiScale when the bubble opens
- `visible: 0`

Functions: `setHintText(text)`, `hideHint()`, `setLbl_color(color)`

Of the component: `Tooltip.show(target, text, look, side = "top", content = null)`, `Tooltip.openPopover(target, content, look, side = "bottom", text = "", options = {})`, `Tooltip.closePopover()`

## TextField

`comp/text-field.js` v26.12

Params:

- `key: "0"`
- `styleName: "light"`: "light", "dark", "modern" ("classic": its old name), "modernDark", "ozden", "ozdenDark", "minimal", "minimalDark" or a name added to TextField.styles
- `type: "text"`
- `width: 350`
- `height: "auto"`
- `leftPadding: 20`
- `rightPadding: 60`
- `titleFontSize: 16`: THE SIZES (the minimal packages make them small)
- `inputFontSize: 20`
- `inputHeight: 40`: px: the row of the text
- `fieldPadding: 14`: px: over and under the title and the text (titlePosition "inside")
- `descriptionFontSize: 14`
- `titlePosition: "inside"`: "inside": the title in the field, over the text. "above": the title over the field (the field is only the row of the text). (Only at create time)
- `titleGap: 4`: px between the title and the field (titlePosition "above")
- `titleText: "INPUT NAME"`
- `placeholder: "input value"`
- `value: ""`
- `maxLength: 30`: 0: no limit (as TextAreaField)
- `showDescription: 0`
- `descriptionText: ""`
- `allowHtml: 0`: 1: titleText, descriptionText and unitText are HTML (only for your own texts)
- `backgroundColor: "#F6F6F6"`
- `focusBackgroundColor: "#F3F4E0"`
- `hoverBackgroundColor: ""`: the field under the mouse (not while it is selected). "": no change
- `lineColor: "#373836"`
- `focusLineColor: "#3D7A6B"`: the accent of the kit (#65A293 was 2.7 : 1 on the field)
- `backBorderColor: Black(0)`
- `focusBackBorderColor: Black(0)`
- `focusBackBorderWidth: 1`: px of the edge while the field is selected: 1 only the edge, 2 the edge and a 1 px line inside it
- `hoverBackBorderColor: ""`: the edge under the mouse (not while it is selected). "": no change
- `backBorderTopRound: 2`
- `backBorderBottomRound: 0`
- `titleTextColor: "#555555"`
- `titleBold: 0`: 1: the title in bold (opensans-bold)
- `titleLetterSpacing: ""`: "": normal. Ex: "0.06em"
- `inputTextColor: "#373836"`
- `inputColorScheme: ""`: "": the page's. "dark": the autofill colors of the browser stay dark (on a dark field)
- `placeholderColor: ""`: "": the color of the browser
- `descriptionTextColor: "#999999"`
- `warningBallBorderColor: "#373836"`
- `required: 0`
- `requiredText: "Required"`
- `requiredColor: "white"`
- `warningText: "Invalid value format"`
- `warningColor: "#E5885E"`
- `animatedWarningBall: 1`
- `warningBallType: "color"`: "color": colored ball, "icon": icon image
- `warningBallSize: 16`: px: the colored ball (warningBallType "color")
- `warningBallBorder: 2`: px: the edge of the colored ball (warningBallBorderColor)
- `warningBorderColor: ""`: the edge of the field while it shows a warning (not while typing). "": no change
- `warningIconSize: 20`
- `requiredIconFile: ""`: image path or data URI. "": built-in icon
- `warningIconFile: ""`: image path or data URI. "": built-in icon
- `requiredIconColor: "#373836"`: built-in required icon color (built-in warning icon uses warningColor)
- `tooltipStyle: { color, hintColor, textColor, border, borderColo… }`: The tooltip of the warning ball (required / warning text), and of the buttons of the field (the show password button of PasswordField)
- `selectStyle: { color, round, spacing, invertIconColor, listBac… }`: The select inside the field (the protocol of UrlField, a TinySelect) and its open list WHY a ground a little darker than the field (in every package but minimal): it shows that there is something to choose, and the space at the start of the select sits right on it (with no ground it looked pushed in).
- `showLeftBox: 0`
- `showRightBox: 0`
- `showUnit: 0`
- `createInput: 1`
- `unitText: ""`
- `unitStyle: { padding, color, textColor, round, fontSize }`
- `onFocus: function (self)`
- `onBlur: function (self)`
- `onChange: function (self)`: the user changed the text (not at create time, not by setValue())

Functions: `applyFormattedValueToInput(value)`, `checkIfInputIsRequiredAndEmpty()`, `isValid()`, `checkInputValue()`, `showWarningIfNotValid(isValid)`, `setTitleText(titleText)`, `setDescriptionText(descriptionText)`, `setMaxLength(count)`, `setPlaceholder(text)`, `setValue(value)`, `getValue()`, `paintFocus(isFocused)`, `applyTextColors(fieldElement)`, `setBackgroundColor(color)`, `setFocusBackgroundColor(color)`, `setLineColor(color)`, `setFocusLineColor(color)`, `setRequired(isRequired)`, `setRequiredText(text)`, `setWarningText(text)`, `setWarningColor(color)`, `setRequiredIcon(path)`, `setWarningIcon(path)`, `setUnitText(text)`, `focusFunc()`, `blurFunc()`, `inputFunc()`

Style packages: `light`, `dark`, `modern`, `modernDark`, `ozden`, `ozdenDark`, `classic`, `minimal`, `minimalDark`

## TextAreaField

`comp/text-area-field.js` v26.12. Made from TextField: its params and functions too.

Params:

- `type: "textarea"`
- `titleText: "MESSAGE"`
- `placeholder: "How can we help you?"`
- `required: 1`
- `minCharCount: 80`: 0, 80
- `showCount: 1`: 0, 1
- `lengthText: "length: "`
- `warningText: "The entered text must be longer than 80"`
- `warningColor: "#E5885E"`
- `maxLength: 255`: 0: no limit
- `height: 170`: 170 (4line)
- `rightPadding: 5`
- `unitStyle: { padding, color, textColor }`
- `scrollBarStyle: { bar_border, bar_round, bar_borderColor, bar_wid… }`: The scroll bar of the text (the params of ScrollBar)

Functions: `setValue(value)`, `getValue()`, `setPlaceholder(text)`, `setMaxLength(count)`, `isValid()`, `focusFunc()`, `blurFunc()`, `inputFunc()`

## PasswordField

`comp/password-field.js` v26.12. Made from TextField: its params and functions too.

Params:

- `required: 0`
- `requiredText: "Password must be entered"`
- `type: "password"`
- `titleText: "PASSWORD"`
- `placeholder: "Enter your password"`
- `warningText: ""`
- `warningColor: "#E5885E"`
- `maxLength: 25`
- `showPassword: 0`
- `showShowPasswordButton: 1`: enable show/hide icon by default
- `showPasswordIconFile: "data:image/svg+xml;utf8," + encodeURIComponent…`: an eye (a page can give its own picture)
- `hidePasswordIconFile: "data:image/svg+xml;utf8," + encodeURIComponent…`: a crossed eye
- `eyeIconSize: ""`: px: the size of the eye (both icons). "": by the height of the field (32; a small field less)
- `showPasswordHintText: "Show Password"`
- `hidePasswordHintText: "Hide Password"`
- `minLength: 0`
- `minLengthWarningText: ""`: "": "Password must be at least (minLength) characters"
- `mustUseNumber: 0`
- `mustUseNumberWarningText: "Password must contain at least one number"`
- `mustUseLetter: 0`
- `mustUseLetterWarningText: "Password must contain at least one letter"`
- `mustUseUppercase: 0`
- `mustUseUppercaseWarningText: "Password must contain at least one uppercase l…`
- `mustUseLowercase: 0`
- `mustUseLowercaseWarningText: "Password must contain at least one lowercase l…`
- `mustUseSpecialChar: 0`
- `mustUseSpecialCharWarningText: "Password must contain at least one special cha…`
- `invertIconColor: 0`

Functions: `isValid()`, `setShowPassword(show)`, `refresh()`

## ItemList

`comp/item-list.js` v26.12

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `width: 600`
- `height: 400`: "auto": grows with the rows (no scrolling)
- `items: []`: Strings or { key, text, description, iconFile, searchText, enabled }. A title row: { type: "section", text: "VIEWS" }
- `layout: "vertical"`: "vertical", "horizontal", "grid"
- `selection: "single"`: "single", "multiple", "none"
- `selectedKeys: []`: The keys selected at create time
- `scrollToSelected: 1`: 1: the list scrolls to the selected item at create time and after setSelected() / select()
- `createItemView: null`: function (item, row, self) { ... } Objects created here go into the row (instead of the icon and texts). Not called for a section.
- `createSectionView: null`: function (item, row, self) { ... } Your own section row (instead of its title)
- `animated: 0`: 1: addItem / removeItem move the rows (a new row fades in, a removed one fades out). setAnimated(0/1)
- `showSearch: 0`: 1: a search box over the list (comp/search-input.js SearchInput must be loaded)
- `searchParams: {}`: More params of the SearchInput. Ex: { placeholder: "Ara", searchIconFile: "../comp/search-input/search.svg" }
- `itemFilter: null`: function (item) { return true; } Only the items it accepts are shown (with the search). setItemFilter()
- `emptyText: "No items"`
- `noResultText: "No results"`
- `enabled: 1`
- `useScrollBar: 1`: basic/scroll-bar.js. 0: the scrollbar of the browser.
- `ariaLabel: "List"`
- `onItemClick: function (self, item, index, event)`
- `onChange: function (self, selectedItems)`: Not at create time, not by setItems(), not with silent: 1
- `styleName: "ozden"`: "ozden", "ozdenDark", "light", "dark", "gallery", "galleryDark", "minimal", "minimalDark" or a name added to ItemList.styles
- `style: { box, list, row, tile, section, hover, pressed, selected, disabled, focus, icon, title, desc, check, empty, search, scrollBar }`: The ozden style package (default)

Functions: `setItems(items)`, `getItems()`, `getItem(key)`, `getRow(key)`, `addItem(item, index = -1)`, `removeItem(key, silent = 0)`, `updateItem(key, changes = {})`, `getSelectedKeys()`, `getSelected()`, `setSelected(keys, silent = 0)`, `select(key, silent = 0)`, `unselect(key, silent = 0)`, `clearSelection(silent = 0)`, `search(text)`, `setItemFilter(fn)`, `setLayout(layout)`, `setSelection(selection)`, `setEnabled(enabled)`, `setAnimated(value)`, `scrollToItem(key)`, `focusItem(key)`, `forEach(func)`, `refresh()`, `setActiveKey(key)`

Style packages: `ozden`, `classic`, `ozdenDark`, `light`, `dark`, `gallery`, `galleryDark`, `minimal`, `minimalDark`

## SelectBox

`comp/select-box.js` v26.12

Params:

- `key: "0"`
- `width: 240`
- `height: 44`
- `options: []`: [{ value, label, description, iconFile, group, disabled }] or ["A", "B"]
- `value: null`: Single: a value or null. Multiple: [values]
- `multiple: 0`
- `searchable: "auto"`: 1, 0, "auto" (more than autoSearchCount options)
- `autoSearchCount: 8`
- `clearable: 0`: 1: Clear button in the field
- `closeOnSelect: null`: null: 1 for single, 0 for multiple
- `showSelectAll: 1`: Multiple: "Select all" and "Clear" buttons
- `placeholder: "Select..."`
- `searchPlaceholder: "Search..."`
- `emptyText: "No results"`
- `selectAllText: "Select all"`
- `clearText: "Clear"`
- `moreText: "+{count}"`: Multiple: field text when many are selected. Ex: "Apple, Banana +3"
- `fieldLabelCount: 2`: Multiple: how many labels are written in the field
- `panelMinWidth: 220`
- `panelMaxHeight: 320`
- `maxRenderCount: 300`
- `enabled: 1`
- `useScrollBar: 1`: basic/scroll-bar.js on the list (load it first). 0: the scrollbar of the browser (hidden by basic.css in Chrome).
- `useSearchInput: 1`: 1: the search box is a SearchInput when comp/search-input.js is loaded first (style.searchInput). 0: the own input (style.search)
- `fullHeightList: 0`: 1: the list opens from the top of the page to its bottom, as wide as the field, at its left. (box.setFullHeightList())
- `scale: null`: Multiplies every size. null: basic.uiScale (1, or 1 / page.zoom on a fitted page). (Only at create time)
- `ariaLabel: ""`
- `createItemView: null`: function (option, row, self) { ... } Your own rows: the list is an ItemList (load comp/item-list.js first). Its look: style.itemList
- `createValueView: null`: function (option, field, self) { ... } Your own view of the selected option in the field (single selection)
- `onChange: function (self)`: self.value, self.getSelectedOptions()
- `onOpen: function (self)`
- `onClose: function (self)`
- `onSearch: null`: function (self, text) { } The page searches (a server, a big list): called when the list opens and when its search text changes; the box shows self.options as they are (no search of its own) and the page gives the matches with setOptions(). Searchable then.
- `styleName: "light"`: "light" ("classic": its old name), "dark", "ozden", "ozdenDark", "minimal", "minimalDark" or a name added to SelectBox.styles
- `style: { field, fieldHover, fieldFocus, focus, fieldText, fieldOption, placeholder, arrow, panel, searchInput, search, option, optionActive, optionSelected, optionDisabled, description, group, highlight, empty, footerButton, divider, disabled, itemListStyleName, itemList, scrollBar }`: Light style package (default)

Functions: `open(startText = "")`, `close()`, `toggle()`, `isOpen()`, `setValue(value, silent = 0)`, `getValue()`, `getSelectedOptions()`, `setOptions(options, silent = 1)`, `clear(silent = 0)`, `setEnabled(enabled)`, `setPlaceholder(text)`, `focus()`, `setFullHeightList(value)`

Style packages: `light`, `dark`, `classic`, `ozden`, `ozdenDark`, `minimal`, `minimalDark`

## DatePicker

`comp/date-picker.js` v26.11

Params:

- `key: "0"`
- `width: 220`: Field width (not used if inline: 1)
- `height: 44`: Field height (not used if inline: 1)
- `date: null`: Date, "YYYY-MM-DD" or null
- `minDate: null`: Date, "YYYY-MM-DD" or null
- `maxDate: null`: Date, "YYYY-MM-DD" or null
- `format: "DD.MM.YYYY"`: Tokens: YYYY, MMMM, MMM, MM, M, DD, D, dddd, ddd
- `language: "en"`: "en", "tr"
- `firstDayOfWeek: 1`: 0: Sunday, 1: Monday
- `placeholder: ""`: Empty: uses the language text
- `inline: 0`: 1: Calendar is always visible, no field.
- `scale: null`: Multiplies every size. null: basic.uiScale (1, or 1 / page.zoom on a fitted page). (Only at create time)
- `enabled: 1`
- `closeOnSelect: 1`
- `showTodayButton: 1`
- `showClearButton: 1`
- `onChange: function (self)`: self.date (Date or null), self.value ("YYYY-MM-DD"), self.dateText
- `onOpen: function (self)`
- `onClose: function (self)`
- `styleName: "light"`: "light" ("classic": its old name), "dark", "minimal", "minimalDark" or a name added to DatePicker.styles
- `style: { field, fieldHover, fieldFocus, focus, fieldText, placeholder, icon, panel, title, arrow, weekDay, day, today, selectedDay, disabledDay, footerButton, divider, disabled }`: Light style package (default)

Functions: `setDate(date, silent = 0)`, `getDate()`, `open()`, `close()`, `toggle()`, `isOpen()`, `setEnabled(enabled)`, `setMinDate(date)`, `setMaxDate(date)`, `refresh()`

Style packages: `light`, `dark`, `classic`, `minimal`, `minimalDark`

## Dialog

`comp/dialog.js` v26.12

Params:

- `key: "0"`
- `width: 460`: the card (a number); a small screen: as wide as the screen
- `titleText: ""`
- `messageText: ""`
- `allowHtml: 0`: 1: the title and the message are HTML (only for your own texts)
- `fields: []`: [{ key, titleText, placeholder, value, required, maxLength, validate }]
- `content: null`: function (dialog) {}: objects in the body
- `buttons: []`: [{ text, type, key, iconFile, align, ask, ariaLabel, onClick }]
- `closeOnCover: 1`: a click on the cover closes it
- `closeOnEscape: 1`
- `autoOpen: 1`
- `removeOnClose: 1`: 0: close() only hides it; open() shows it again
- `useScrollBar: 1`: basic/scroll-bar.js on a long body (when it is loaded before). 0: no bar (basic.css hides the bar of the browser).
- `ariaLabel: ""`: when there is no title
- `variant: ""`: "": the buttons in a row at the bottom; "centered": the texts in the middle, the buttons one under the other
- `topIconFile: ""`: "centered": the icon at the top (a file, or an "<svg" text drawn with currentColor or LIGHT / STRONG)
- `topIconTone: ""`: "centered": "cyan", "orange", "yellow", "green", "blue": the circle and the icon in its tones; "": gray
- `scale: null`: every size multiplied (Ex: 1.5). null: basic.uiScale (1 / page.zoom on a page fitted with page.fit())
- `onOpen: function (self)`
- `onClose: function (self, reason, buttonKey)`: reason: "button", "escape", "cover", "api"
- `styleName: "ozden"`: "ozden", "ozdenDark", "light", "dark", "minimal", "minimalDark" or a name added to Dialog.styles
- `style: { cover, card, title, message, status, footer, fieldStyleName, centered, buttons, scrollBar }`: The ozden style package (default): the first dialog of smart-button-3-ozden.htm

Functions: `open()`, `close(reason = "api", buttonKey = "")`, `isOpen()`, `setBusy(busy, buttonKey = "")`, `isBusy()`, `setStatus(text, type = "info")`, `setTitleText(text)`, `setMessageText(text)`, `getValues()`, `getButton(key)`

Style packages: `ozden`, `ozdenDark`, `light`, `dark`, `minimal`, `minimalDark`

Of the component: `Dialog.confirm(params = {})`, `Dialog.alert(params = {})`, `Dialog.prompt(params = {})`

## Tabs

`comp/tabs.js` v26.12

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `width: "auto"`
- `height: "auto"`
- `tabs: []`: [{ key, text, iconFile, count, badge, disabled, closable, selectedColor, selectedTextColor, selectedIconFile }] or ["A", "B"]
- `value: null`: Key of the active tab. null: the first enabled tab.
- `variant: "underline"`: "underline", "pill" (Only at create time)
- `vertical: 0`: 1: Tabs are stacked. (Only at create time)
- `fullWidth: 0`: 1: Tabs share the bar width equally. (Only at create time)
- `closable: 0`: 1: Every tab has a close (x) button. (A tab can also set its own "closable".)
- `addButton: 0`: 1: "+" button at the end of the bar.
- `showArrows: "auto"`: "auto": Arrow buttons when the tabs do not fit. 0: Never.
- `panels: 0`: 1: A content Box for every tab. (Only at create time)
- `panelHeight: "auto"`: Height of the panels area. Ex: 300 or "auto" (grows with the content)
- `useScrollBar: 1`: panelHeight a number: basic/scroll-bar.js on a taller panel (when it is loaded before). 0: no bar.
- `barWidth: 200`: vertical + panels: Width of the tab bar. (The panels take the rest.)
- `scale: null`: Multiplies every size. null: basic.uiScale (1, or 1 / page.zoom on a fitted page). (Only at create time)
- `enabled: 1`
- `ariaLabel: "Tabs"`
- `onChange: function (self)`: self.value, self.previousValue, self.getActiveTab()
- `onReselect: function (self)`: A click (or Enter / Space) on the active tab: self.value
- `onClose: function (self, tab)`: Return false to keep the tab.
- `onAdd: function (self)`
- `styleName: "light"`: "light" ("classic": its old name), "modern", "dark", "minimal", "minimalDark" or a name added to Tabs.styles
- `style: { bar, pillBar, tab, tabHover, tabActive, pillActive, tabDisabled, indicator, pillIndicator, icon, count, badge, close, addButton, arrow, focus, panel, scrollBar, disabled }`: Light style package (default)

Functions: `setValue(value, silent = 0)`, `getValue()`, `getActiveTab()`, `getTab(key)`, `getTabs()`, `getIndex(key = box.value)`, `setTabs(tabs, silent = 1)`, `addTab(tab, index = -1, silent = 1)`, `removeTab(key, silent = 0)`, `updateTab(key, changes)`, `setCount(key, count)`, `setBadge(key, badge = 1)`, `setTabEnabled(key, enabled)`, `setEnabled(enabled)`, `getPanel(key = box.value)`, `startPanel(key)`, `endPanel()`, `setPanelContent(key, createContent)`, `refresh()`, `focus()`

Style packages: `light`, `modern`, `dark`, `classic`, `minimal`, `minimalDark`

## TreeView

`comp/tree-view.js` v26.10

Params:

- `key: "0"`
- `width: 260`
- `height: 320`: "auto": no scrolling, the tree grows with its rows.
- `items: []`: [NODE] (See NODE above)
- `value: null`: Key of the selected node. null: nothing is selected.
- `emptyText: "No items"`
- `typeAhead: 1`: 1: Typing a letter jumps to the next row that starts with it.
- `useScrollBar: 1`: basic/scroll-bar.js (when it is loaded). 0: the scrollbar of the browser.
- `enabled: 1`
- `ariaLabel: "Tree"`
- `onSelect: function (self, node)`: self.value, self.previousValue
- `onActivate: function (self, node, event)`: Double click or Enter (event.type: "dblclick" or "keydown")
- `toggleOnDoubleClick: 1`: 0: a double click does not open / close the row (Ex: it renames it)
- `onToggle: function (self, node)`: node.expanded: 1 or 0
- `onHover: function (self, node)`: node: null when the mouse leaves the rows
- `onLoadChildren: function (self, node)`: hasChildren: 1 and no children. Call self.setChildren(node.key, [...]).
- `styleName: "light"`: "light" ("classic": its old name), "modern", "dark", "minimal", "minimalDark" or a name added to TreeView.styles
- `style: { box, row, rowHover, rowSelected, rowFocus, arrow, icon, tag, note, disabled, empty, scrollBar }`: Light style package (default)

Functions: `setItems(items, value = box.value)`, `getItems()`, `getNode(key)`, `getParent(key)`, `getPath(key)`, `getRowElem(key)`, `getSelectedNode()`, `getNodeOfEvent(event)`, `setValue(key, silent = 0)`, `expand(key)`, `collapse(key)`, `toggle(key)`, `expandAll()`, `collapseAll()`, `reveal(key)`, `updateNode(key, props = {})`, `setChildren(key, children)`, `addNode(parentKey, node, position = -1)`, `removeNode(key)`, `setEnabled(enabled)`, `focus()`, `setEmptyText(text)`

Style packages: `light`, `modern`, `dark`, `classic`, `minimal`, `minimalDark`

## DataTable

`comp/data-table.js` v26.12

Params:

- `width: 600`
- `height: 400`
- `columns: []`: See "A COLUMN" above.
- `rows: []`: [[1, "John", "Paris"], ...] or [{ id: 1, name: "John", city: "Paris" }, ...]
- `idIndex: 0`: The id of a row array: row[idIndex]
- `idKey: "id"`: The id of a row object: row[idKey]
- `sortKey: ""`: "": the order of the data
- `sortDirection: "asc"`: "asc" or "desc"
- `sortRows: 1`: 0: a sort shows its arrow and calls onSort; the rows keep the order of their data (a server orders them)
- `canSelect: 1`: 0: a click runs onRowClick, no row is selected
- `rowHeight: "auto"`: "auto": as high as its text (more lines); a number: one line, cut with "..."
- `titleText: ""`: "": no title in the header
- `showSearch: 0`: 1: a search box in the header (comp/search-input.js SearchInput must be loaded)
- `searchParams: {}`: More params of the SearchInput. Ex: { placeholder: "Ara" }
- `rowFilter: null`: function (data) { return true; } Only the rows it accepts are seen (with the search). setRowFilter()
- `paintCell: null`: function (cell, value, row, self): paints a cell (cell.color, cell.label.textColor...) when it is made and when its value changes; paintCells() runs it again on the made cells (a state the data does not hold). null: none
- `emptyText: "There are no records."`
- `noResultText: "No records found."`
- `sortIconFile: "data:image/svg+xml;utf8," + encodeURIComponent…`
- `useScrollBar: 1`: basic/scroll-bar.js ScrollBar
- `bottomSpace: 0`: px of empty room under the last row (something of the page covers the lower edge). setBottomSpace()
- `multiple: 0`: 1: more rows can be selected (Shift, Cmd / Ctrl + a click or an arrow, Cmd / Ctrl + A)
- `canSelectCell: 0`: 1: a cell of the selected row is selected too: Left / Right, Tab go from cell to cell
- `onRowClick: function (self, row)`: A click on a row, or Enter on the selected row
- `onSelect: function (self, row)`: The selected row changed (row: null when nothing is selected), the selected rows (multiple: getSelectedIds()) or the selected cell (canSelectCell: self.selectedColumn). Not with silent: 1
- `onSort: function (self)`: self.sortKey, self.sortDirection
- `onCopy: function (self, text, copied)`: The selection went to the clipboard (Cmd / Ctrl + C, copySelection()). copied: what was selected at the press, { ids, column } (column: the one of the copied cell, null when rows were copied); the selection may be another one now
- `onColumnResize: function (self, column)`: A drag changed the width of a column (column.width: a number now)
- `onRowDoubleClick: function (self, row, column, event)`: column: the column of the cell under the mouse, or null
- `onContextMenu: null`: function (self, row, column, x, y, event): a right click on a row, or the menu key on the selected one; open your menu at x, y (px of the window). null: the menu of the browser
- `styleName: "light"`: "light" ("classic": its old name), "plain", "dark", "minimal", "minimalDark" or a name added to DataTable.styles
- `style: { box, focus, selectedCell, header, headerTitle, search, searchStyleName, titleHintStyleName, titleRow, titleCell, titleIcon, sortIcon, row, empty, scrollBar }`: Light style package (default)

Functions: `setRows(rows)`, `updateRows(rows)`, `addRow(data)`, `updateRow(data)`, `removeRow(id)`, `clearRows()`, `getRows()`, `getRow(id)`, `sortBy(key, direction = "asc")`, `clearSort()`, `search(text, key = "")`, `setRowFilter(fn)`, `setBottomSpace(px)`, `select(id, silent = 0)`, `selectCell(id, key, silent = 0)`, `selectIds(ids, silent = 0)`, `selectAll(silent = 0)`, `clearSelection(silent = 0)`, `getSelectedId()`, `getSelectedData()`, `getSelectedIds()`, `getSelectedText(withTitles = 0)`, `copySelection(withTitles = 0)`, `getCellOfEvent(event)`, `paintCells()`, `scrollToRow(id)`, `setColumnWidth(key, width)`, `setTitleText(text)`, `getBiggestId()`

Style packages: `light`, `plain`, `dark`, `classic`, `minimal`, `minimalDark`

## Splitter

`comp/splitter.js` v26.11

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `left: 0`
- `top: 0`
- `width: "100%"`
- `height: "100%"`
- `direction: "horizontal"`: "horizontal": side by side, "vertical": one under the other
- `firstSize: "30%"`: px or a part of the box
- `secondSize: null`: px or a part of the box: the second area keeps its size (firstSize is not used)
- `minFirst: 60`: px
- `minSecond: 60`: px
- `keyStep: 16`: px: an arrow key moves the line this much
- `ariaLabel: "Change the sizes of the areas"`
- `onChange: function (self)`: The line moves. (Not at create time, not with silent: 1)
- `onChangeEnd: function (self)`: The line is let go.
- `styleName: "light"`: "light", "dark", "minimal", "minimalDark" or a name added to Splitter.styles
- `style: { line, grip, lineHover, lineFocus, focus }`: Light style package (default)

Functions: `setFirstSize(size, silent = 0)`, `getFirstSize()`, `setAreaVisible(areaName, value)`, `setTheme(styleName)`

Style packages: `light`, `dark`, `minimal`, `minimalDark`

## StatusBar

`comp/status-bar.js` v26.11

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `left: 0`
- `width: "100%"`
- `height: 28`
- `messageText: ""`
- `messageTone: ""`: "", "success", "warn", "error", "info"
- `items: []`: [{ key, text, icon, tone, ariaLabel, onClick }, "Text"]
- `busy: 0`
- `ariaLabel: "Status bar"`
- `styleName: "light"`: "light", "dark", "minimal", "minimalDark" or a name added to StatusBar.styles
- `style: { box, layout, message, dot, busy, part, partHover, tones, focus }`: Light style package (default)

Functions: `setMessageText(text, tone = "", showTime = 0)`, `setBusy(value)`, `setItems(items)`, `getItem(key)`, `setItemText(key, text)`, `setItemVisible(key, value)`, `setTheme(styleName)`

Style packages: `light`, `dark`, `minimal`, `minimalDark`

## CodeEditor

`comp/code-editor.js` v26.12

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `left: 0`
- `top: 0`
- `width: "100%"`
- `height: 320`
- `value: ""`: The text
- `language: "text"`: A name of CodeEditor.languages
- `tabSize: 4`: The spaces of one level
- `readOnly: 0`
- `showLineNumbers: 1`
- `wrapLines: 0`: 1: a long line goes on in the next row (0: the view scrolls sideways)
- `placeholder: ""`
- `changeDelay: 0`: ms: onChange waits for the typing to rest
- `ariaLabel: "Code"`
- `completionItems: []`: Code completion: [{ text, insertText, kind, description, parent }] (Ex: the tables and the columns of a database)
- `completeKeywords: 1`: The keywords of the language are in the list too, after the items
- `completeWhileTyping: 1`: The list opens by itself while typing. 0: only with Ctrl + Space
- `minCompletionLetters: 2`: The letters of a word that open it while typing
- `searchable: 1`: Ctrl (macOS: Cmd) + F opens the bar of find and replace. 0: the key is left to the page
- `findTexts: { find, replace, matchCase, wholeWord, previous,… }`: The texts of the bar of find and replace
- `onChange: function (self)`: self.value changed. (Not at create time, not with silent: 1)
- `onCursorChange: function (self)`: self.cursorLine, self.cursorColumn (from 1)
- `styleName: "light"`: "light", "dark", "minimal", "minimalDark" or a name added to CodeEditor.styles
- `style: { box, text, gutter, activeLine, selection, placeholder, scrollBar, completionList, completionRow, completionActive, completionMatch, completionNote, findBar, findField, findButton, findCount, found, kinds }`: Light style package (default)

Functions: `setValue(value, silent = 0)`, `getValue()`, `insertText(text)`, `getSelectedText()`, `setLanguage(language)`, `setReadOnly(value)`, `setShowLineNumbers(value)`, `setWrapLines(value)`, `getTopLine()`, `scrollToLine(lineNumber)`, `setTabSize(size)`, `goToLine(lineNumber)`, `focusEditor()`, `setTheme(styleName)`, `setCompletionItems(items)`, `openCompletion()`, `closeCompletion()`, `isCompletionOpen()`, `openFind(withReplace = 0)`, `closeFind()`, `isFindOpen()`, `setFindText(text)`, `findNext()`, `findPrevious()`, `replaceFound(text = null)`, `replaceAllFound(text = null)`, `setSearchable(value)`

Style packages: `light`, `dark`, `minimal`, `minimalDark`

Of the component: `CodeEditor.colorHtml(text, language = "text", styleName = "light")`

## ScrollingText

`comp/scrolling-text.js` v26.12

Params:

- `width: 200`
- `height: "auto"`: As high as the text (with the padding)
- `labelText: ""`
- `allowHtml: 0`: 1: the text is HTML (only for your own texts)
- `mode: "always"`: "always": it slides again and again; "hover": only while the mouse is over it
- `speed: 40`: px in a second
- `waitTime: 1.2`: s: at the start and at the end (the longest wait: a short slide waits less)
- `minWaitTime: 0.5`: s: the wait of a very short slide (a few hidden letters are read quickly, but not in a blink)
- `fullWaitDistance: 120`: px: a slide this long (or longer) waits the whole waitTime; a shorter one waits less
- `styleName: "classic"`: "classic" or a name added to ScrollingText.styles
- `style: { box, label, fade }`

Functions: `setLabelText(text)`, `refresh()`

Style packages: `classic`

## LoadingScreen

`comp/loading-screen.js` v26.12

Params:

- `left: 0`
- `top: 0`
- `width: "100%"`
- `height: "100%"`
- `styleName: "light"`: "light", "dark", "ozden", "ozdenDark", "minimal", "minimalDark" or a name added to LoadingScreen.styles
- `iconFile: ""`: An image file (Ex: the app icon)
- `iconSvg: ""`: Or an SVG text (works with no file, also offline)
- `titleText: ""`
- `allowHtml: 0`: 1: titleText and messageText are HTML, only for your own texts (Ex: "Please wait.<br>It takes a few seconds.")
- `messageText: ""`
- `spinnerType: "clock"`: "clock" (the default wait, the user), "ring", "dots", "none"
- `progress: -1`: 0 - 1: a progress bar is shown. -1: no progress bar
- `opened: 1`: 0: created closed, open() shows it
- `minDuration: 600`: ms. A close() before this time waits. (No short flash on a fast load)
- `fadeDuration: 0.35`: seconds
- `removeOnClose: 0`: 1: The object is removed after it is closed (a splash screen that is used once)
- `onClose: function (self)`: After the fade out
- `style: { box, layout, icon, title, message, spinner, dots, clock, progress }`

Functions: `open()`, `close()`, `setTitleText(text)`, `setMessageText(text)`, `setProgress(value)`

Style packages: `light`, `ozden`, `ozdenDark`, `dark`, `minimal`, `minimalDark`

## JsonEditor

`comp/json-editor.js` v26.12

Params:

- `key: "0"`: Your name for this object: read it in a callback (self.key)
- `left: 0`
- `top: 0`
- `width: "100%"`
- `height: 400`
- `value: []`: A list or an object (or its JSON text). The editor reads it into its rows: the value of the page does not change.
- `titleText: ""`: The name of the value at the start of the path. "": texts.list or texts.object
- `noteText: ""`: A soft line under the title (Ex: what a row holds)
- `columns: []`: [A COLUMN] (See A COLUMN above): the columns of an empty list; the kind and the choices of a column
- `showTitleBar: "auto"`: "auto": when there is a title, a note or a table opened in a cell. 1: always
- `showHint: 1`: The keys of the cells at the bottom
- `showViewSwitch: 1`: Table | JSON and the copy of the JSON at the top right. 0: the page shows the text itself (a Text view of its own)
- `exactNumbers: 0`: 1: a number JavaScript keeps another way (0.123456789012345678, 9007199254740993) is not taken from a cell, a paste or the JSON view: the cell keeps its value, the status and the next getValue() say why (a page that saves the JSON of a database)
- `pictureBase: ""`: The address the relative pictures of the cells are read from. "": the page
- `ariaLabel: ""`: "": the titleText
- `texts: { list, object, name, value, addRow, addColumn, a… }`
- `onChange: function (self, value)`: The value changed in the table: a list or an object. (Not at create time, not with setValue())
- `onPickColor: null`: function (self, cell) { }: your own color picker for a color cell (See A CELL above). null: the one of the browser
- `onPickPicture: null`: function (self, cell) { }: a list of pictures for a picture cell (a click on its picture). null: the address is written
- `colorOf: null`: function (value, self) { return a color }: the color a swatch paints, when only the page can read it (Ex: a token of another document). null: the value
- `optionsOf: null`: function (key, value, self) { return [choices] or null }: the choices of a text of this name (a column, a row of an object), besides columns
- `styleName: "light"`: "light", "dark", "minimal", "minimalDark" or a name added to JsonEditor.styles
- `style: { box, colors, fontSize, headFontSize, titleFontSize, codeFontFamily, rowHeight, headHeight, scrollBarSize, scrollBarInset, scrollBarHoverInset, popupShadow, searchStyleName, search, menuStyleName, window }`: Light style package (default)

Functions: `getValue()`, `setValue(value)`, `setJsonText(text)`, `getJsonText()`, `setView(view)`, `getView()`, `undo()`, `redo()`, `hasChanges()`, `setTitleText(titleText, noteText = box.noteText)`, `focus()`

Style packages: `light`, `dark`, `minimal`, `minimalDark`

Of the component: `JsonEditor.open(options = {})`

