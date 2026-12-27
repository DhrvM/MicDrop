#pragma once
#import <AppKit/AppKit.h>

// Keep in sync with UiPhase and NativeUpdate in the Rust bridge.
typedef enum {
    MDIdle, MDLoading, MDListening, MDSpeaking, MDTranscribing, MDCleaning, MDSuccess, MDError, MDLocalSuccess, MDCopied
} MDPhase;

static inline NSString *mdPhaseTitle(MDPhase phase) {
    switch (phase) {
        case MDLoading: return @"Loading model…";
        case MDListening: return @"● Listening";
        case MDSpeaking: return @"● Speaking";
        case MDTranscribing: return @"Transcribing…";
        case MDCleaning: return @"Cleaning up…";
        case MDSuccess: return @"✓ Inserted";
        case MDLocalSuccess: return @"✓ Inserted · Local cleanup";
        case MDCopied: return @"✓ Transcript copied";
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
    const char *error_title;
    int error_actions; // Copy 1, Retry 2, Permissions 4, History 8
    int cleanup_level; // 0 unavailable, 1 None, 2 Light, 3 Medium, 4 High
} MDUpdate;
