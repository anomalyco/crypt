// Minimal NSSpellChecker helper for macOS.
// Note: pkg/ui and libs/scribe do not yet draw spellcheck underlines or replacement menus,
// so these helpers are exposed for future editor wiring and no fake Settings toggle is shown.
#import <AppKit/AppKit.h>
#include <stdint.h>
#include <string.h>

enum { SpellMaxText = 65536, SpellMaxWord = 256, SpellMaxGuesses = 8 };

// Finds the first misspelled word in UTF-8 `text` starting at UTF-8 byte `offset`.
// Returns ((uint64_t)byte_location << 32) | (uint64_t)byte_length, or 0 when none is found.
uint64_t blood_crypt_spell_check(const uint8_t *text, uint64_t len, uint64_t offset) {
    if (!text || len == 0 || len > SpellMaxText || offset >= len) return 0;
    @autoreleasepool {
        if (!NSThread.isMainThread) return 0;
        NSString *prefix = [[NSString alloc] initWithBytes:text length:(NSUInteger)offset encoding:NSUTF8StringEncoding];
        NSString *whole = [[NSString alloc] initWithBytes:text length:(NSUInteger)len encoding:NSUTF8StringEncoding];
        if (!whole || (offset > 0 && !prefix)) return 0;
        NSInteger startU16 = (NSInteger)(prefix ? prefix.length : 0);
        if (startU16 < 0 || (NSUInteger)startU16 >= whole.length) return 0;

        NSSpellChecker *checker = [NSSpellChecker sharedSpellChecker];
        if (!checker) return 0;
        NSRange range = [checker checkSpellingOfString:whole startingAt:startU16];
        if (range.location == NSNotFound || range.length == 0) return 0;
        if (NSMaxRange(range) > whole.length) return 0;

        NSString *before = [whole substringToIndex:range.location];
        NSString *word = [whole substringWithRange:range];
        NSUInteger byteLoc = [before lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        NSUInteger byteLen = [word lengthOfBytesUsingEncoding:NSUTF8StringEncoding];
        if (byteLen == 0 || byteLoc + byteLen > len) return 0;
        return ((uint64_t)byteLoc << 32) | (uint64_t)byteLen;
    }
}

// Writes up to SpellMaxGuesses newline-separated replacement suggestions for `word` into `out`.
// Returns bytes written, or 0 when none are available.
uint64_t blood_crypt_spell_guesses(const uint8_t *word, uint64_t word_len, uint8_t *out, uint64_t cap) {
    if (!word || word_len == 0 || word_len > SpellMaxWord || !out || cap == 0) return 0;
    @autoreleasepool {
        if (!NSThread.isMainThread) return 0;
        NSString *str = [[NSString alloc] initWithBytes:word length:(NSUInteger)word_len encoding:NSUTF8StringEncoding];
        if (!str.length) return 0;
        NSSpellChecker *checker = [NSSpellChecker sharedSpellChecker];
        if (!checker) return 0;
        NSArray<NSString *> *guesses = [checker guessesForWordRange:NSMakeRange(0, str.length)
                                                           inString:str
                                                           language:checker.language
                                             inSpellDocumentWithTag:0];
        if (!guesses.count) return 0;
        uint64_t written = 0;
        NSUInteger count = 0;
        for (NSString *g in guesses) {
            if (count >= SpellMaxGuesses) break;
            NSData *d = [g dataUsingEncoding:NSUTF8StringEncoding];
            if (!d.length) continue;
            uint64_t need = (written > 0 ? 1u : 0u) + (uint64_t)d.length;
            if (written + need > cap) break;
            if (written > 0) out[written++] = '\n';
            [d getBytes:out + written length:d.length];
            written += (uint64_t)d.length;
            count++;
        }
        return written;
    }
}
