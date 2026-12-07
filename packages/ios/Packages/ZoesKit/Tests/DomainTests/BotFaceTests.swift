import Testing
@testable import Domain

@Suite("Bot face")
struct BotFaceTests {
    @Test("a face reads back what it wrote")
    func roundTrip() {
        for eyes in BotFace.Eyes.allCases {
            for tone in BotFace.Tone.allCases {
                let face = BotFace(eyes: eyes, tone: tone)
                #expect(BotFace(avatar: face.avatar) == face)
            }
        }
        #expect(BotFace(eyes: .round, tone: .teal).avatar == "face:round:teal")
    }

    @Test("an emoji or empty avatar is the default face, and an unknown tone keeps its eyes")
    func fallbacks() {
        #expect(BotFace(avatar: "🔎") == BotFace())
        #expect(BotFace(avatar: "") == BotFace(eyes: .mascot, tone: .graphite))
        #expect(BotFace(avatar: nil) == BotFace())
        #expect(BotFace(avatar: "face:wink:mauve") == BotFace(eyes: .wink, tone: .graphite))
        #expect(BotFace(avatar: "face:wink:Teal") == BotFace(eyes: .wink, tone: .teal))
    }

    @Test("each tone is the desktop's colour")
    func tones() {
        #expect(BotFace.Tone.allCases.map(\.hex) == [0x6c6c6c, 0x59725d, 0x896353, 0x7f637c, 0x586d89, 0x7d6948, 0x886267, 0x4a7275])
    }
}
