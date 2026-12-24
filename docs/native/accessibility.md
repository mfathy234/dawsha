# Accessibility of the native app

## Keyboard

- Tab and Shift+Tab move through controls in the order they are drawn. Enter or Space presses the focused one. The ring shows only for keyboard focus; a mouse press hides it.
- Arrows move inside a menu or a list. A run of rows next to each other is one Tab stop. Left and Right change a focused slider or drop-down.
- In a dialog or popup, Tab stays inside it, starts at a control that destroys nothing, and closing it returns the keyboard to where it was.
- A permission question is never focused on its own, and Allow loses focus once pressed.
- The terminal and the code editor keep Tab. Ctrl+F6 (Ctrl+Shift+F6 backwards) leaves them for the controls. Esc or a click gives the keyboard back.

Not reachable by keyboard:

- Splitters, drag handles, the recording seek bar, and drag and drop.
- The code editor is not a Tab stop, so Tab cannot bring you back into it.
- Settings, the team board, arranging Home, the start-new dialog and the resume picker keep their own Tab handling.
- A drop-down cannot be opened from the keyboard. Left and Right step through its choices instead.
- On a terminal screen, Tab in a text field that was opened with the mouse still goes to the terminal.

## Contrast and motion

- When Windows high contrast is on, edges and the focus ring are drawn in strong colours. The app keeps its own theme and does not take the Windows palette, which the released app does through Chromium.
- When Windows animations are off, button, switch, slide and entrance animations, spinners and Pip stay still. The setting is read once a second. A button that already exists keeps the timing it was made with.

## Arabic and Asian input

| Place | Composition |
| --- | --- |
| Code editor, HTTP body and query editors | Composed text is underlined at the caret, inserted once, and is one undo step |
| Terminal | The candidate window follows the cursor and only the finished text is sent |
| Chat box | iced `text_editor` handles it |
| URL and other one-line fields | iced `text_input` handles it |

None of this has been tried with a real input method.

## Screen readers

Narrator and NVDA see one unnamed window. Nothing inside it is announced: no names, roles, states, focus moves, terminal output or notifications. The app cannot be used with a screen reader.

iced 0.14 publishes no accessibility tree. Closing the gap would take:

1. AccessKit on the window (through winit), with a UI Automation provider.
2. A name, role, state and rectangle from every shared control, plus a label for each icon button.
3. Focus changes reported from `ui/focus`.
4. A text provider for the terminal, the code editor and the chat, with live announcements for new output and permission questions.

The first three are a milestone of their own. The fourth is likely larger than the other three together.
