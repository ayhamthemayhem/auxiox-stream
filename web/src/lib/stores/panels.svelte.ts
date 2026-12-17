// The player's two sheets, open from the player bar and from the keyboard (Q for the queue,
// C for the credits in now playing).
class Panels {
	queue = $state(false);
	credits = $state(false);
}

export const panels = new Panels();
