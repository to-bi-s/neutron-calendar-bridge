import * as original from '../../src/main/video-links';
import { agree } from './agree';
export * from '../../src/main/video-links';
export const conferenceLines = agree('conferenceLines', original.conferenceLines);
export const conferenceOfIcsText = agree('conferenceOfIcsText', original.conferenceOfIcsText);
export const icsHasConferenceRemoval = agree('icsHasConferenceRemoval', original.icsHasConferenceRemoval);
export const firstVeventOf = agree('firstVeventOf', original.firstVeventOf);
export const restoreConferenceLines = agree('restoreConferenceLines', original.restoreConferenceLines);
