# Changelog

## v0.1.12

- **Animals can attack.** As an animal (NPC > Animals), the attack button (right trigger / left mouse button) now bites, claws or mauls the person or animal in front of you. Before, it did nothing: the game gives a player animal no attack of its own, and people only ran away.
- How hard depends on the animal: a bear, big cat, alligator, crocodile, shark or boar downs a person in two hits; a dog, coyote, fox, deer, horse or monkey in four or five; a venomous snake bites hard but slowly; a cat, rat, bird or other small animal only nips. The game plays its own hit reactions, knock-downs and deaths, and counts them as yours.
- New setting "Animals can attack" (on by default) and an optional extra key "Animal Attack" in the launcher.

## v0.1.11

- **Current preset**: the top row of the menu (and of the Presets page) shows which preset the character wears now, with its whole folder path (for example `female peds / woman worker / 054 / 06`). Choose it to open that preset.
- It stays right after Wear, a preset hotkey, a kept preset coming back, a character switch and a save load: the mod compares what the character wears with the presets it put on, so it also knows the preset after the game restarts. If you change a piece afterwards it says "(changed)"; when no preset is on, it says "none" and names the last preset this character wore.
- A preset's page says "wearing now" next to Wear when it is the one on.

## v0.1.10

- Presets kept for a character ("Persist for character") work again as before: they are put on right after a save loads, completely, chains and other NPC clothes included.
- "Wear" on a preset no longer waits 12 seconds for clothing sets the game has let go of. Before, a change could wait that long and then come without some pieces, because the game had let go of clothing sets the mod still counted as asked for; the mod now asks for them again.
- A kept preset with a piece the game won't put on is no longer put on again every few seconds.
- "Wear" (or a preset hotkey) on a character with another preset kept stays on until you switch characters or load a save; then the kept preset comes back.
- Built on the newest VIper.

## v0.1.9

- Rebuilt by the VIper store's CI from the same source; no functional change.

## v0.1.8

- With a leg holster on, a holstered pistol now goes into it, whatever belt you wear. Before, some tactical belts without a holster of their own kept it floating at the hip. New setting "Leg holster takes the pistol" (on by default).

## v0.1.1

- Presets are now files in folders. There is no limit on how many, and each gets a name when you save it.
- A preset always saves everything: the character, all clothes and the whole body. Your old presets are brought over.
- The whole menu works on other people: focus on somebody and press F8. Change their clothes and body, or replace them with a preset or any NPC.
- New "Custom models" section and folder. For now a custom model is a piece under your own name; 3D models of your own are not supported yet.
- The built-in list has more pieces and more words for them.
- New wardrobe screen: choose a piece, then its style, with a camera on the part you change. Turn the character and zoom in.
- The camera stands in front of your character while the menu is open. It can be switched off.
- Shapes, colors and hair of one body part are now in one place.
- "Clothes that fit" and "Parts that fit" show what is made for your character.
- The body editor opens the same menu from everywhere.
- Menu rows say what they do.
- Lists are in the right order: 1, 2, 3.
- The menu is no longer cut off on some screens.
- The rescan tool has a progress bar and explains itself first.
