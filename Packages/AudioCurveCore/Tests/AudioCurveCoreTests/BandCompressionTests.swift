import Foundation
import Testing
import CAudioCurveDSP
@testable import AudioCurveCore

private struct CompressionCase: Decodable {
    let f: Double, hl: Double, softenS: Double, adjust: Double, soft: Double, loud: Double, cr: Double
    let gain45: Double, gain20: Double
}

private func uniformProfile(_ hl: Double) -> HearingProfile {
    var p = HearingProfile.flat()
    let a = Audiogram(points: Audiogram.standardFrequencies.map { AudiogramPoint(frequencyHz: $0, thresholdDBHL: hl) })
    p.left = a
    p.right = a
    return p
}

@Test func compressionCasesMatchFixture() throws {
    let url = try #require(Bundle.module.url(forResource: "compression-cases", withExtension: "json", subdirectory: "Fixtures"))
    let rows = try JSONDecoder().decode([CompressionCase].self, from: Data(contentsOf: url))
    #expect(rows.count >= 10)
    for r in rows {
        let i = try #require(Bands.centers.firstIndex(of: r.f))
        var p = uniformProfile(r.hl)
        AudiogramEditing.setCompression(&p, ear: .left, band: i, percent: r.adjust)
        let b = FittingRule.bands(for: p, ear: .left, strength: 1, softenS: r.softenS / 100, prescription: .speech)[i]
        #expect(abs(b.gainSoftDB - r.soft) < 0.001, "soft \(r)")
        #expect(abs(b.gainLoudDB - r.loud) < 0.001, "loud \(r)")
        #expect(abs(b.compressionRatio - r.cr) < 0.001, "cr \(r)")
        #expect(abs(FittingRule.gainDB(b, inputLevelDBFS: -45) - r.gain45) < 0.001, "gain45 \(r)")
        #expect(abs(FittingRule.gainDB(b, inputLevelDBFS: -20) - r.gain20) < 0.001, "gain20 \(r)")
    }
}

@Test func softenSLeavesMusicAlone() {
    var p = exampleProfile()
    let plain = FittingRule.bands(for: p, ear: .left, strength: 1, prescription: .music)
    for b in 0..<Bands.count { AudiogramEditing.setCompression(&p, ear: .left, band: b, percent: 100) }
    #expect(FittingRule.bands(for: p, ear: .left, strength: 1, softenS: 1, prescription: .music) == plain)
}

@Test func paramsPassSoftenS() {
    let p = exampleProfile()
    let plain = FittingRule.params(profile: p, strength: 0.5, mpoDBFS: -3, outputGainDB: 0, mode: .auto)
    let soft = FittingRule.params(profile: p, strength: 0.5, softenS: 0.75, mpoDBFS: -3, outputGainDB: 0, mode: .auto)
    let want = FittingRule.bands(for: p, ear: .left, strength: 0.5, softenS: 0.75, prescription: .speech)
    #expect(soft.left.9.compression_ratio == want[9].compressionRatio)
    #expect(soft.left.9.compression_ratio > plain.left.9.compression_ratio)
    #expect(soft.left.7.compression_ratio == plain.left.7.compression_ratio)
    #expect(soft.music_left.9.compression_ratio == plain.music_left.9.compression_ratio)
}

@Test func compressionEditingClampsAndResets() {
    var p = HearingProfile.flat()
    AudiogramEditing.setCompression(&p, ear: .right, band: 9, percent: 130)
    #expect(p.compression(.right)[9] == 100)
    AudiogramEditing.setCompression(&p, ear: .right, band: 9, percent: -130)
    #expect(p.compression(.right)[9] == -100)
    AudiogramEditing.setCompression(&p, ear: .right, band: 9, percent: .nan)
    #expect(p.compression(.right)[9] == -100)
    AudiogramEditing.setCompression(&p, ear: .right, band: 12, percent: 10)
    AudiogramEditing.setCompression(&p, ear: .right, band: 9, percent: 0)
    #expect(p == .flat())
}

@Test func compressionValidation() {
    var p = HearingProfile.flat()
    p.leftCompression[3] = 100.5
    #expect(validationError(p) == .compressionOutOfRange(.left, band: 3))
    var q = HearingProfile.flat()
    q.rightCompression.removeLast()
    #expect(validationError(q) == .wrongCompressionCount(.right))
}

@Test func oldProfilesReadAsZeroCompression() throws {
    let p = exampleProfile()
    let data = try JSONEncoder().encode(p)
    let text = String(decoding: data, as: UTF8.self)
    #expect(!text.contains("ompression"))
    #expect(try JSONDecoder().decode(HearingProfile.self, from: data) == p)
    var q = p
    AudiogramEditing.setCompression(&q, ear: .left, band: 9, percent: 40)
    #expect(try JSONDecoder().decode(HearingProfile.self, from: JSONEncoder().encode(q)) == q)
}

@Test func oldLevelSettingsReadAsZeroSoftenS() throws {
    let old = Data(#"{"strength":50,"inputGainDB":0,"outputGainDB":-5,"tone":30,"mpoDBFS":-3}"#.utf8)
    let l = try JSONDecoder().decode(LevelSettings.self, from: old)
    #expect(l.softenS == 0 && l.tone == 30)
    let new = LevelSettings(strength: 50, inputGainDB: 0, outputGainDB: 0, tone: 0, mpoDBFS: -3, softenS: 40)
    #expect(try JSONDecoder().decode(LevelSettings.self, from: JSONEncoder().encode(new)) == new)
}
