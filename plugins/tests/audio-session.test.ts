/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

// iOS tells other apps that they can carry on only when the session is deactivated, which no page
// can see. So this reads the Swift: it keeps the rule, and doesn't prove that iOS follows it.
const sources = import.meta.glob<string>('../{media,microphone}/ios/Sources/*Plugin.swift', {
    query: '?raw',
    import: 'default',
    eager: true,
});

/** The body of a method that is indented by two spaces. */
function method(plugin: string, name: string): string {
    const source = Object.entries(sources).find(([file]) => file.endsWith(`/${plugin}.swift`))?.[1] ?? '';
    const body = source.match(new RegExp(`\\n  [^\\n]*func ${name}\\([^]*?\\n  }\\n`))?.[0];
    if (!body) throw new Error(`${plugin}.swift has no ${name}().`);

    return body;
}

describe('other apps get the audio back after a recording on iOS', () => {
    it('ends the session unless the media plugin answers that it plays', () => {
        expect(method('MicrophonePlugin', 'finish')).toContain('giveBackAudio()');
        expect(method('MicrophonePlugin', 'giveBackAudio')).toMatch(
            /if answers\["playing"\] != nil \{[^}]*\} else \{\s*try\? session\.setActive\(false, options: \.notifyOthersOnDeactivation\)/,
        );
    });

    it('does not count audio that is paused or ended as playing', () => {
        expect(method('MediaPlugin', 'answerInUse')).toMatch(/guard [^{]*player\.timeControlStatus != \.paused/);
    });

    it('takes the session and its category back to play again', () => {
        expect(method('MediaPlugin', 'carryOn')).toContain('takeAudio()');
        expect(method('MediaPlugin', 'takeAudio')).toMatch(/setCategory\(\.playback[^]*setActive\(true\)/);
    });
});
