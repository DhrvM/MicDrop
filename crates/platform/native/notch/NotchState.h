#pragma once
#import <AppKit/AppKit.h>

// Keep in sync with UiPhase and NativeUpdate in the Rust bridge.
typedef enum {
    MDIdle, MDLoading, MDListening, MDSpeaking, MDTranscribing, MDCleaning, MDSuccess, MDError
} MDPhase;

static inline NSString *mdPhaseTitle(MDPhase phase) {
    switch (phase) {
        case MDLoading: return @"Loading model…";
        case MDListening: return @"● Listening";
        case MDSpeaking: return @"● Speaking";
        case MDTranscribing: return @"Transcribing…";
        case MDCleaning: return @"Cleaning up…";
        case MDSuccess: return @"✓ Inserted";
        case MDError: return @"Needs attention";
        default: return @"Ready";
    }
}

typedef void (*MDAction)(void *, int, double);
typedef void (*MDPoll)(void *);
typedef struct {
    int phase;
    int recording;
    int busy;
    double elapsed_seconds;
    float rms;
    const char *transcript;
    const char *error;
    double opacity;
} MDUpdate;
