import Foundation
import Testing
@testable import AudioCurveCore

@Test func roundTrip() {
    let state = PluginState(version: PluginState.currentVersion, profile: exampleProfile(), sourceID: UUID())
    let decoded = PluginState.decode(state.encoded())
    #expect(decoded == state)
    #expect(decoded.profile != nil)
}

@Test func missingDataYieldsNilProfile() {
    #expect(PluginState.decode(nil).profile == nil)
}

@Test func corruptDataYieldsNilProfile() {
    #expect(PluginState.decode(Data("{".utf8)).profile == nil)
}

@Test func unknownVersionYieldsNilProfile() {
    let state = PluginState(version: 99, profile: exampleProfile())
    #expect(PluginState.decode(state.encoded()).profile == nil)
}

@Test func invalidProfileYieldsNil() {
    var p = HearingProfile.flat()
    p.left = Audiogram(points: [125, 250, 500].map { AudiogramPoint(frequencyHz: $0, thresholdDBHL: 0) })
    let state = PluginState(version: PluginState.currentVersion, profile: p)
    #expect(PluginState.decode(state.encoded()).profile == nil)
}

@Test func stateWithoutSourceIDDecodes() throws {
    let old = PluginState(version: PluginState.currentVersion, profile: exampleProfile()).encoded()
    #expect(!String(decoding: old, as: UTF8.self).contains("sourceID"))
    let decoded = PluginState.decode(old)
    #expect(decoded.profile == exampleProfile())
    #expect(decoded.sourceID == nil)
}

private func resolve(_ profile: HearingProfile?, source: UUID?, current: WorkingCopy?, known: UUID? = nil) -> WorkingCopy? {
    PluginState.resolve(host: PluginState(version: PluginState.currentVersion, profile: profile, sourceID: source),
                        current: current) { $0 == known }
}

@Test func resolveKeepsCurrentWhenHostHasNoProfile() {
    let id = UUID()
    let current = WorkingCopy(profile: exampleProfile(), sourceID: id)
    #expect(resolve(nil, source: nil, current: current) == current)
    #expect(resolve(nil, source: UUID(), current: current) == current)
    #expect(resolve(nil, source: nil, current: nil) == nil)
}

@Test func resolvePrefersHostProfileWithItsOwnSource() {
    let id = UUID()
    let current = WorkingCopy(profile: .flat(), sourceID: UUID())
    let host = exampleProfile()
    #expect(resolve(host, source: id, current: current, known: id) == WorkingCopy(profile: host, sourceID: id))
    #expect(resolve(host, source: id, current: nil, known: id) == WorkingCopy(profile: host, sourceID: id))
}

@Test func resolveNeverPairsAHostProfileWithTheCurrentSource() {
    let current = WorkingCopy(profile: .flat(), sourceID: UUID())
    let host = exampleProfile()
    let withoutSource = WorkingCopy(profile: host, sourceID: nil)
    #expect(resolve(host, source: nil, current: current, known: current.sourceID) == withoutSource)
    #expect(resolve(host, source: UUID(), current: current, known: current.sourceID) == withoutSource)
}
