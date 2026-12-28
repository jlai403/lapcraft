#include <jni.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    int64_t time_nanos;
    float speed_mps;
    int32_t throttle;
    int32_t brake;
    int32_t gear;
    float rpm;
    float position_x;
    float position_y;
    float position_z;
    int32_t lap_count;
    int32_t best_lap_time_ms;
    int32_t last_lap_time_ms;
    int32_t flags;
    int32_t car_code;
    float fuel;
    float tyre_temp_fl;
    float tyre_temp_fr;
    float tyre_temp_rl;
    float tyre_temp_rr;
    int32_t packet_id;
    int32_t has_steering;
    float steering;
    int32_t current_lap_time_ms;
} SampleOut;

typedef struct {
    int32_t lap_number;
    int64_t start_nanos;
    int64_t end_nanos;
    int32_t lap_time_ms;
    int32_t source;
} LapBoundaryOut;

typedef struct {
    SampleOut sample;
    int32_t has_boundary;
    LapBoundaryOut boundary;
    uint8_t reason[64];
} DatagramOut;

typedef struct {
    int32_t lap_time_ms;
    uint64_t sample_count;
    uint8_t reason[64];
} CaptureOut;

extern int64_t lc_tel_decrypt(const uint8_t *datagram, size_t len, uint8_t *out, size_t out_len);
extern int32_t lc_tel_decode_sample(const uint8_t *datagram, size_t len, int64_t received_at, SampleOut *out, uint8_t *reason, size_t reason_len);
extern int32_t lc_tel_parse(const uint8_t *decrypted, size_t len, int64_t received_at, SampleOut *out);
extern uint64_t lc_tel_abi_version(void);
extern uint64_t lc_tel_new(void);
extern int32_t lc_tel_free(uint64_t handle);
extern int32_t lc_tel_request_capture(uint64_t handle, int64_t expected_start_nanos);
extern int32_t lc_tel_cancel_capture(uint64_t handle);
extern int32_t lc_tel_disconnect(uint64_t handle);
extern int32_t lc_tel_datagram(uint64_t handle, const uint8_t *bytes, size_t len, int64_t received_at, DatagramOut *out);
extern int32_t lc_tel_handle_boundary(uint64_t handle, const LapBoundaryOut *boundary, CaptureOut *out);
extern int64_t lc_tel_copy_samples(uint64_t handle, SampleOut *out, size_t out_len);
extern int64_t lc_tel_last_failure(uint64_t handle, uint8_t *out, size_t out_len);
extern uint64_t lc_tel_pps(uint64_t handle, int64_t now_nanos);
extern uint64_t lc_tel_accepted(uint64_t handle);
extern uint64_t lc_tel_decode_errors(uint64_t handle);
extern int32_t lc_tel_current_lap(uint64_t handle);
extern int64_t lc_tel_current_lap_start(uint64_t handle);

typedef struct {
    int32_t x0;
    int32_t y0;
    int32_t x1;
    int32_t y1;
} HudBox;

typedef struct {
    int32_t timer_ms;
    float score;
    float margin;
} HudReadOut;

typedef struct {
    int64_t clip_ms;
    int32_t timer_ms;
    float margin;
    float score;
} HudRead;

typedef struct {
    int64_t start_ms;
    double slope;
    double rms_residual_ms;
} HudFitOut;

typedef struct {
    uint64_t handle;
    HudBox bounds;
} HudPrepareOut;

typedef struct {
    int64_t start_ms;
    uint64_t inliers;
    uint64_t total;
    double rms_ms;
    double slope;
} HudVoteOut;

extern uint64_t lc_hud_abi_version(void);
extern uint64_t lc_hud_new(const uint8_t *atlas, size_t atlas_len);
extern int32_t lc_hud_free(uint64_t handle);
extern int64_t lc_hud_format_timer(int32_t ms, uint8_t *out, size_t out_len);
extern int32_t lc_hud_glyphs_cell_width(uint64_t handle);
extern int32_t lc_hud_glyphs_cell_height(uint64_t handle);
extern uint64_t lc_hud_glyphs_class_count(uint64_t handle);
extern int32_t lc_hud_glyphs_index_of(uint64_t handle, uint8_t ch);
extern int32_t lc_hud_prepare(const int32_t *gray, size_t gray_len, int32_t width, int32_t height, HudPrepareOut *out);
extern int32_t lc_hud_prepare_bounds(const int32_t *gray, size_t gray_len, int32_t width, int32_t height, const HudBox *bounds, HudPrepareOut *out);
extern int32_t lc_hud_prepare_with(const int32_t *gray, size_t gray_len, int32_t width, int32_t height, const HudBox *bounds, const HudBox *slots, size_t slots_len, HudPrepareOut *out);
extern int32_t lc_hud_prepared_free(uint64_t handle);
extern int32_t lc_hud_read_prepared(uint64_t engine, uint64_t prepared, int32_t lap_time_ms, int32_t span_ms, int64_t clip_ms, int64_t start_max_ms, int64_t slack_ms, HudReadOut *out);
extern int32_t lc_hud_read_near_prepared(uint64_t engine, uint64_t prepared, int32_t center_ms, int32_t slack_ms, HudReadOut *out);
extern int32_t lc_hud_calibrate(const int32_t *gray, size_t gray_len, int32_t width, int32_t height, HudBox *out, size_t out_len);
extern HudBox lc_hud_frame_rect(const HudBox *bounds, int32_t width, int32_t height);
extern int64_t lc_hud_implied_start_ms(int64_t clip_ms, int32_t timer_ms, int32_t lap_time_ms, int32_t span_ms);
extern int64_t lc_hud_probe_positions(int64_t clip_duration_ms, int32_t span_ms, uint64_t count, int64_t *out, size_t out_len);
extern int64_t lc_hud_keyframe_probes(const int64_t *positions, size_t positions_len, const int64_t *keyframes, size_t keyframes_len, int64_t lap_start_ms, int64_t lap_end_ms, uint64_t min_probes, int64_t *out, size_t out_len);
extern int32_t lc_hud_fit(const HudRead *reads, size_t reads_len, int32_t lap_time_ms, int32_t span_ms, double frame_ms, HudFitOut *out);
extern int32_t lc_hud_vote(const HudRead *reads, size_t reads_len, int32_t lap_time_ms, int32_t span_ms, double tolerance_ms, double step_ms, double start_min_ms, int32_t has_start_max, double start_max_ms, int32_t has_min_margin, float min_margin, int32_t drop_stalled, HudVoteOut *out);

static uint8_t *copy_bytes(JNIEnv *env, jbyteArray arr, jsize *out_len) {
    if (arr == NULL) {
        *out_len = 0;
        return NULL;
    }
    jsize len = (*env)->GetArrayLength(env, arr);
    *out_len = len;
    if (len <= 0) {
        return NULL;
    }
    uint8_t *buf = malloc((size_t)len);
    if (buf == NULL) {
        return NULL;
    }
    (*env)->GetByteArrayRegion(env, arr, 0, len, (jbyte *)buf);
    if ((*env)->ExceptionCheck(env)) {
        free(buf);
        return NULL;
    }
    return buf;
}

static void put_u32(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xff);
    p[1] = (uint8_t)((v >> 8) & 0xff);
    p[2] = (uint8_t)((v >> 16) & 0xff);
    p[3] = (uint8_t)((v >> 24) & 0xff);
}

static void put_u64(uint8_t *p, uint64_t v) {
    put_u32(p, (uint32_t)(v & 0xffffffffu));
    put_u32(p + 4, (uint32_t)((v >> 32) & 0xffffffffu));
}

static void put_f32(uint8_t *p, float v) {
    uint32_t bits;
    memcpy(&bits, &v, sizeof(bits));
    put_u32(p, bits);
}

static int32_t *copy_ints(JNIEnv *env, jintArray arr, jsize *out_len) {
    *out_len = 0;
    if (arr == NULL) {
        return NULL;
    }
    jsize len = (*env)->GetArrayLength(env, arr);
    *out_len = len;
    if (len <= 0) {
        return NULL;
    }
    int32_t *buf = malloc((size_t)len * sizeof(int32_t));
    if (buf == NULL) {
        return NULL;
    }
    (*env)->GetIntArrayRegion(env, arr, 0, len, (jint *)buf);
    if ((*env)->ExceptionCheck(env)) {
        free(buf);
        return NULL;
    }
    return buf;
}

static int64_t *copy_longs(JNIEnv *env, jlongArray arr, jsize *out_len) {
    *out_len = 0;
    if (arr == NULL) {
        return NULL;
    }
    jsize len = (*env)->GetArrayLength(env, arr);
    *out_len = len;
    if (len <= 0) {
        return NULL;
    }
    int64_t *buf = malloc((size_t)len * sizeof(int64_t));
    if (buf == NULL) {
        return NULL;
    }
    (*env)->GetLongArrayRegion(env, arr, 0, len, (jlong *)buf);
    if ((*env)->ExceptionCheck(env)) {
        free(buf);
        return NULL;
    }
    return buf;
}

static float *copy_floats(JNIEnv *env, jfloatArray arr, jsize *out_len) {
    *out_len = 0;
    if (arr == NULL) {
        return NULL;
    }
    jsize len = (*env)->GetArrayLength(env, arr);
    *out_len = len;
    if (len <= 0) {
        return NULL;
    }
    float *buf = malloc((size_t)len * sizeof(float));
    if (buf == NULL) {
        return NULL;
    }
    (*env)->GetFloatArrayRegion(env, arr, 0, len, (jfloat *)buf);
    if ((*env)->ExceptionCheck(env)) {
        free(buf);
        return NULL;
    }
    return buf;
}

static void put_i32(uint8_t *p, int32_t v) {
    put_u32(p, (uint32_t)v);
}

static void put_f64(uint8_t *p, double v) {
    uint64_t bits;
    memcpy(&bits, &v, sizeof(bits));
    put_u64(p, bits);
}

static void pack_sample(const SampleOut *s, uint8_t *p) {
    put_u64(p, (uint64_t)s->time_nanos);
    put_f32(p + 8, s->speed_mps);
    put_u32(p + 12, (uint32_t)s->throttle);
    put_u32(p + 16, (uint32_t)s->brake);
    put_u32(p + 20, (uint32_t)s->gear);
    put_f32(p + 24, s->rpm);
    put_f32(p + 28, s->position_x);
    put_f32(p + 32, s->position_y);
    put_f32(p + 36, s->position_z);
    put_u32(p + 40, (uint32_t)s->lap_count);
    put_u32(p + 44, (uint32_t)s->best_lap_time_ms);
    put_u32(p + 48, (uint32_t)s->last_lap_time_ms);
    put_u32(p + 52, (uint32_t)s->flags);
    put_u32(p + 56, (uint32_t)s->car_code);
    put_f32(p + 60, s->fuel);
    put_f32(p + 64, s->tyre_temp_fl);
    put_f32(p + 68, s->tyre_temp_fr);
    put_f32(p + 72, s->tyre_temp_rl);
    put_f32(p + 76, s->tyre_temp_rr);
    put_u32(p + 80, (uint32_t)s->packet_id);
    put_u32(p + 84, (uint32_t)s->has_steering);
    put_f32(p + 88, s->steering);
    put_u32(p + 92, (uint32_t)s->current_lap_time_ms);
}

JNIEXPORT jbyteArray JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeDecrypt(JNIEnv *env, jclass cls, jbyteArray datagram) {
    (void)cls;
    jsize len = 0;
    uint8_t *bytes = copy_bytes(env, datagram, &len);
    if (bytes == NULL) {
        return NULL;
    }
    uint8_t *out = malloc((size_t)len);
    if (out == NULL) {
        free(bytes);
        return NULL;
    }
    int64_t written = lc_tel_decrypt(bytes, (size_t)len, out, (size_t)len);
    free(bytes);
    if (written <= 0) {
        free(out);
        return NULL;
    }
    jbyteArray result = (*env)->NewByteArray(env, (jsize)written);
    if (result != NULL) {
        (*env)->SetByteArrayRegion(env, result, 0, (jsize)written, (const jbyte *)out);
    }
    free(out);
    return result;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeDecode(JNIEnv *env, jclass cls, jbyteArray datagram, jlong received_at_nanos, jbyteArray out) {
    (void)cls;
    jsize len = 0;
    uint8_t *bytes = copy_bytes(env, datagram, &len);
    if (bytes == NULL && len > 0) {
        return 3;
    }
    if (out == NULL || (*env)->GetArrayLength(env, out) < 96) {
        free(bytes);
        return 3;
    }
    SampleOut sample;
    memset(&sample, 0, sizeof(sample));
    uint8_t reason[64];
    memset(reason, 0, sizeof(reason));
    int32_t status = lc_tel_decode_sample(bytes, (size_t)len, (int64_t)received_at_nanos, &sample, reason, sizeof(reason));
    free(bytes);
    if (status == 1) {
        uint8_t packed[96];
        pack_sample(&sample, packed);
        (*env)->SetByteArrayRegion(env, out, 0, 96, (const jbyte *)packed);
    }
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeParse(JNIEnv *env, jclass cls, jbyteArray decrypted, jlong received_at_nanos, jbyteArray out) {
    (void)cls;
    jsize len = 0;
    uint8_t *bytes = copy_bytes(env, decrypted, &len);
    if (bytes == NULL && len > 0) {
        return 3;
    }
    if (out == NULL || (*env)->GetArrayLength(env, out) < 96) {
        free(bytes);
        return 3;
    }
    SampleOut sample;
    memset(&sample, 0, sizeof(sample));
    int32_t status = lc_tel_parse(bytes, (size_t)len, (int64_t)received_at_nanos, &sample);
    free(bytes);
    if (status == 1) {
        uint8_t packed[96];
        pack_sample(&sample, packed);
        (*env)->SetByteArrayRegion(env, out, 0, 96, (const jbyte *)packed);
    }
    return (jint)status;
}

static void pack_datagram(const DatagramOut *d, uint8_t *p) {
    memset(p, 0, 192);
    pack_sample(&d->sample, p);
    put_u32(p + 96, (uint32_t)d->has_boundary);
    put_u32(p + 100, (uint32_t)d->boundary.lap_number);
    put_u64(p + 104, (uint64_t)d->boundary.start_nanos);
    put_u64(p + 112, (uint64_t)d->boundary.end_nanos);
    put_u32(p + 120, (uint32_t)d->boundary.lap_time_ms);
    put_u32(p + 124, (uint32_t)d->boundary.source);
    memcpy(p + 128, d->reason, 64);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeAbiVersion(JNIEnv *env, jclass cls) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_abi_version();
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeNewSession(JNIEnv *env, jclass cls) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_new();
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeFreeSession(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_tel_free((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeRequestCapture(JNIEnv *env, jclass cls, jlong handle, jlong expected_start_nanos) {
    (void)env;
    (void)cls;
    return (jint)lc_tel_request_capture((uint64_t)handle, (int64_t)expected_start_nanos);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeCancelCapture(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_tel_cancel_capture((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeDisconnect(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_tel_disconnect((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeDatagram(JNIEnv *env, jclass cls, jlong handle, jbyteArray datagram, jlong received_at_nanos, jbyteArray out) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 192) {
        return 3;
    }
    jsize len = 0;
    uint8_t *bytes = copy_bytes(env, datagram, &len);
    if (bytes == NULL && len > 0) {
        return 3;
    }
    DatagramOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_tel_datagram((uint64_t)handle, bytes, (size_t)len, (int64_t)received_at_nanos, &result);
    free(bytes);
    uint8_t packed[192];
    pack_datagram(&result, packed);
    (*env)->SetByteArrayRegion(env, out, 0, 192, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeHandleBoundary(JNIEnv *env, jclass cls, jlong handle, jint lap_number, jlong start_nanos, jlong end_nanos, jint lap_time_ms, jint source, jbyteArray out) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 80) {
        return 3;
    }
    LapBoundaryOut boundary;
    boundary.lap_number = (int32_t)lap_number;
    boundary.start_nanos = (int64_t)start_nanos;
    boundary.end_nanos = (int64_t)end_nanos;
    boundary.lap_time_ms = (int32_t)lap_time_ms;
    boundary.source = (int32_t)source;
    CaptureOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_tel_handle_boundary((uint64_t)handle, &boundary, &result);
    uint8_t packed[80];
    memset(packed, 0, sizeof(packed));
    put_u32(packed, (uint32_t)result.lap_time_ms);
    put_u64(packed + 8, result.sample_count);
    memcpy(packed + 16, result.reason, 64);
    (*env)->SetByteArrayRegion(env, out, 0, 80, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeCopySamples(JNIEnv *env, jclass cls, jlong handle, jbyteArray out, jint count) {
    (void)cls;
    if (count <= 0) {
        return 0;
    }
    if (count > 1000000 || out == NULL || (*env)->GetArrayLength(env, out) < count * 96) {
        return -1;
    }
    SampleOut *samples = calloc((size_t)count, sizeof(SampleOut));
    if (samples == NULL) {
        return -1;
    }
    int64_t copied = lc_tel_copy_samples((uint64_t)handle, samples, (size_t)count);
    if (copied < 0) {
        free(samples);
        return -1;
    }
    if (copied > count) {
        copied = count;
    }
    uint8_t *packed = malloc((size_t)copied * 96);
    if (packed == NULL) {
        free(samples);
        return -1;
    }
    for (int64_t i = 0; i < copied; i++) {
        pack_sample(&samples[i], packed + i * 96);
    }
    (*env)->SetByteArrayRegion(env, out, 0, (jsize)(copied * 96), (const jbyte *)packed);
    free(packed);
    free(samples);
    return (jint)copied;
}

JNIEXPORT jbyteArray JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeLastFailure(JNIEnv *env, jclass cls, jlong handle) {
    (void)cls;
    uint8_t buffer[512];
    int64_t written = lc_tel_last_failure((uint64_t)handle, buffer, sizeof(buffer));
    if (written <= 0) {
        return NULL;
    }
    jbyteArray result = (*env)->NewByteArray(env, (jsize)written);
    if (result != NULL) {
        (*env)->SetByteArrayRegion(env, result, 0, (jsize)written, (const jbyte *)buffer);
    }
    return result;
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativePps(JNIEnv *env, jclass cls, jlong handle, jlong now_nanos) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_pps((uint64_t)handle, (int64_t)now_nanos);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeAccepted(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_accepted((uint64_t)handle);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeDecodeErrors(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_decode_errors((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeCurrentLap(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_tel_current_lap((uint64_t)handle);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_protocol_BloodTelemetry_nativeCurrentLapStart(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jlong)lc_tel_current_lap_start((uint64_t)handle);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeAbiVersion(JNIEnv *env, jclass cls) {
    (void)env;
    (void)cls;
    return (jlong)lc_hud_abi_version();
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeNew(JNIEnv *env, jclass cls, jbyteArray atlas) {
    (void)cls;
    jsize len = 0;
    uint8_t *bytes = copy_bytes(env, atlas, &len);
    if (bytes == NULL && len > 0) {
        return 0;
    }
    uint64_t handle = lc_hud_new(bytes, (size_t)len);
    free(bytes);
    return (jlong)handle;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeFree(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_hud_free((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeCellWidth(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_hud_glyphs_cell_width((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeCellHeight(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_hud_glyphs_cell_height((uint64_t)handle);
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeClassCount(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jlong)lc_hud_glyphs_class_count((uint64_t)handle);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeIndexOf(JNIEnv *env, jclass cls, jlong handle, jchar ch) {
    (void)env;
    (void)cls;
    return (jint)lc_hud_glyphs_index_of((uint64_t)handle, (uint8_t)ch);
}

JNIEXPORT jstring JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeFormatTimer(JNIEnv *env, jclass cls, jint ms) {
    (void)cls;
    uint8_t buffer[64];
    int64_t written = lc_hud_format_timer((int32_t)ms, buffer, sizeof(buffer));
    if (written <= 0 || written >= (int64_t)sizeof(buffer)) {
        return NULL;
    }
    buffer[written] = 0;
    return (*env)->NewStringUTF(env, (const char *)buffer);
}

static void pack_prepare_out(uint8_t *p, const HudPrepareOut *out) {
    put_u64(p, out->handle);
    put_i32(p + 8, out->bounds.x0);
    put_i32(p + 12, out->bounds.y0);
    put_i32(p + 16, out->bounds.x1);
    put_i32(p + 20, out->bounds.y1);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativePrepare(JNIEnv *env, jclass cls, jintArray gray, jint width, jint height, jbyteArray out) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 24) {
        return 3;
    }
    jsize len = 0;
    int32_t *buf = copy_ints(env, gray, &len);
    if (buf == NULL && len > 0) {
        return 3;
    }
    HudPrepareOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_prepare(buf, (size_t)len, (int32_t)width, (int32_t)height, &result);
    free(buf);
    uint8_t packed[24];
    memset(packed, 0, sizeof(packed));
    pack_prepare_out(packed, &result);
    (*env)->SetByteArrayRegion(env, out, 0, 24, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativePrepareBounds(
    JNIEnv *env,
    jclass cls,
    jintArray gray,
    jint width,
    jint height,
    jint x0,
    jint y0,
    jint x1,
    jint y1,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 24) {
        return 3;
    }
    jsize len = 0;
    int32_t *buf = copy_ints(env, gray, &len);
    if (buf == NULL && len > 0) {
        return 3;
    }
    HudBox bounds = {(int32_t)x0, (int32_t)y0, (int32_t)x1, (int32_t)y1};
    HudPrepareOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_prepare_bounds(buf, (size_t)len, (int32_t)width, (int32_t)height, &bounds, &result);
    free(buf);
    uint8_t packed[24];
    memset(packed, 0, sizeof(packed));
    pack_prepare_out(packed, &result);
    (*env)->SetByteArrayRegion(env, out, 0, 24, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativePrepareWith(
    JNIEnv *env,
    jclass cls,
    jintArray gray,
    jint width,
    jint height,
    jint x0,
    jint y0,
    jint x1,
    jint y1,
    jintArray slots,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 24) {
        return 3;
    }
    jsize len = 0;
    int32_t *buf = copy_ints(env, gray, &len);
    if (buf == NULL && len > 0) {
        return 3;
    }
    jsize slot_len = 0;
    int32_t *slot_buf = copy_ints(env, slots, &slot_len);
    if (slot_buf == NULL && slot_len > 0) {
        free(buf);
        return 3;
    }
    size_t count = (size_t)(slot_len / 4);
    HudBox *boxes = count > 0 ? malloc(count * sizeof(HudBox)) : NULL;
    if (boxes == NULL && count > 0) {
        free(buf);
        free(slot_buf);
        return 3;
    }
    for (size_t i = 0; i < count; i++) {
        boxes[i].x0 = slot_buf[i * 4];
        boxes[i].y0 = slot_buf[i * 4 + 1];
        boxes[i].x1 = slot_buf[i * 4 + 2];
        boxes[i].y1 = slot_buf[i * 4 + 3];
    }
    HudBox bounds = {(int32_t)x0, (int32_t)y0, (int32_t)x1, (int32_t)y1};
    HudPrepareOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_prepare_with(buf, (size_t)len, (int32_t)width, (int32_t)height, &bounds, boxes, count, &result);
    free(boxes);
    free(slot_buf);
    free(buf);
    uint8_t packed[24];
    memset(packed, 0, sizeof(packed));
    pack_prepare_out(packed, &result);
    (*env)->SetByteArrayRegion(env, out, 0, 24, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativePreparedFree(JNIEnv *env, jclass cls, jlong handle) {
    (void)env;
    (void)cls;
    return (jint)lc_hud_prepared_free((uint64_t)handle);
}

static void pack_read_out(uint8_t *p, const HudReadOut *out) {
    put_i32(p, out->timer_ms);
    put_f32(p + 4, out->score);
    put_f32(p + 8, out->margin);
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeReadPrepared(
    JNIEnv *env,
    jclass cls,
    jlong engine,
    jlong prepared,
    jint lap_time_ms,
    jint span_ms,
    jlong clip_ms,
    jlong start_max_ms,
    jlong slack_ms,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 12) {
        return 3;
    }
    HudReadOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_read_prepared((uint64_t)engine, (uint64_t)prepared, (int32_t)lap_time_ms, (int32_t)span_ms, (int64_t)clip_ms, (int64_t)start_max_ms, (int64_t)slack_ms, &result);
    uint8_t packed[12];
    memset(packed, 0, sizeof(packed));
    pack_read_out(packed, &result);
    (*env)->SetByteArrayRegion(env, out, 0, 12, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeReadNearPrepared(
    JNIEnv *env,
    jclass cls,
    jlong engine,
    jlong prepared,
    jint center_ms,
    jint slack_ms,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 12) {
        return 3;
    }
    HudReadOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_read_near_prepared((uint64_t)engine, (uint64_t)prepared, (int32_t)center_ms, (int32_t)slack_ms, &result);
    uint8_t packed[12];
    memset(packed, 0, sizeof(packed));
    pack_read_out(packed, &result);
    (*env)->SetByteArrayRegion(env, out, 0, 12, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeCalibrate(
    JNIEnv *env,
    jclass cls,
    jintArray gray,
    jint width,
    jint height,
    jintArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 36) {
        return 3;
    }
    jsize len = 0;
    int32_t *buf = copy_ints(env, gray, &len);
    if (buf == NULL && len > 0) {
        return 3;
    }
    HudBox boxes[9];
    memset(boxes, 0, sizeof(boxes));
    int32_t status = lc_hud_calibrate(buf, (size_t)len, (int32_t)width, (int32_t)height, boxes, 9);
    free(buf);
    if (status == 1) {
        jint packed[36];
        for (int i = 0; i < 9; i++) {
            packed[i * 4] = boxes[i].x0;
            packed[i * 4 + 1] = boxes[i].y0;
            packed[i * 4 + 2] = boxes[i].x1;
            packed[i * 4 + 3] = boxes[i].y1;
        }
        (*env)->SetIntArrayRegion(env, out, 0, 36, packed);
    }
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeFrameRect(
    JNIEnv *env,
    jclass cls,
    jint x0,
    jint y0,
    jint x1,
    jint y1,
    jint width,
    jint height,
    jintArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 4) {
        return 3;
    }
    HudBox bounds = {(int32_t)x0, (int32_t)y0, (int32_t)x1, (int32_t)y1};
    HudBox result = lc_hud_frame_rect(&bounds, (int32_t)width, (int32_t)height);
    jint packed[4] = {result.x0, result.y0, result.x1, result.y1};
    (*env)->SetIntArrayRegion(env, out, 0, 4, packed);
    return 1;
}

JNIEXPORT jlong JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeImpliedStartMs(
    JNIEnv *env,
    jclass cls,
    jlong clip_ms,
    jint timer_ms,
    jint lap_time_ms,
    jint span_ms
) {
    (void)env;
    (void)cls;
    return (jlong)lc_hud_implied_start_ms((int64_t)clip_ms, (int32_t)timer_ms, (int32_t)lap_time_ms, (int32_t)span_ms);
}

JNIEXPORT jlongArray JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeProbePositions(
    JNIEnv *env,
    jclass cls,
    jlong clip_duration_ms,
    jint span_ms,
    jlong count
) {
    (void)cls;
    if (count <= 0) {
        return (*env)->NewLongArray(env, 0);
    }
    if (count > 1000000) {
        return NULL;
    }
    int64_t *positions = calloc((size_t)count, sizeof(int64_t));
    if (positions == NULL) {
        return NULL;
    }
    int64_t written = lc_hud_probe_positions((int64_t)clip_duration_ms, (int32_t)span_ms, (uint64_t)count, positions, (size_t)count);
    if (written < 0 || written > count) {
        free(positions);
        return NULL;
    }
    jlongArray result = (*env)->NewLongArray(env, (jsize)written);
    if (result != NULL && written > 0) {
        (*env)->SetLongArrayRegion(env, result, 0, (jsize)written, (const jlong *)positions);
    }
    free(positions);
    return result;
}

JNIEXPORT jlongArray JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeKeyframeProbes(
    JNIEnv *env,
    jclass cls,
    jlongArray positions,
    jlongArray keyframes,
    jlong lap_start_ms,
    jlong lap_end_ms,
    jlong min_probes
) {
    (void)cls;
    jsize positions_len = 0;
    jsize keyframes_len = 0;
    int64_t *pos_buf = copy_longs(env, positions, &positions_len);
    int64_t *key_buf = copy_longs(env, keyframes, &keyframes_len);
    if ((pos_buf == NULL && positions_len > 0) || (key_buf == NULL && keyframes_len > 0)) {
        free(pos_buf);
        free(key_buf);
        return NULL;
    }
    size_t cap = positions_len > 0 ? (size_t)positions_len : 1;
    int64_t *out = calloc(cap, sizeof(int64_t));
    if (out == NULL) {
        free(pos_buf);
        free(key_buf);
        return NULL;
    }
    int64_t written = lc_hud_keyframe_probes(pos_buf, (size_t)positions_len, key_buf, (size_t)keyframes_len, (int64_t)lap_start_ms, (int64_t)lap_end_ms, (uint64_t)min_probes, out, cap);
    free(pos_buf);
    free(key_buf);
    if (written < 0 || written > (int64_t)cap) {
        free(out);
        return NULL;
    }
    jlongArray result = (*env)->NewLongArray(env, (jsize)written);
    if (result != NULL && written > 0) {
        (*env)->SetLongArrayRegion(env, result, 0, (jsize)written, (const jlong *)out);
    }
    free(out);
    return result;
}

static HudRead *pack_reads(JNIEnv *env, jlongArray clip_ms, jintArray timer_ms, jfloatArray margin, jfloatArray score, jsize *out_len) {
    *out_len = 0;
    jsize n_clip = 0;
    jsize n_timer = 0;
    jsize n_margin = 0;
    jsize n_score = 0;
    int64_t *clips = copy_longs(env, clip_ms, &n_clip);
    int32_t *timers = copy_ints(env, timer_ms, &n_timer);
    float *margins = copy_floats(env, margin, &n_margin);
    float *scores = copy_floats(env, score, &n_score);
    if (n_clip != n_timer || n_clip != n_margin || n_clip != n_score || n_clip <= 0) {
        free(clips);
        free(timers);
        free(margins);
        free(scores);
        return NULL;
    }
    HudRead *reads = malloc((size_t)n_clip * sizeof(HudRead));
    if (reads == NULL) {
        free(clips);
        free(timers);
        free(margins);
        free(scores);
        return NULL;
    }
    for (jsize i = 0; i < n_clip; i++) {
        reads[i].clip_ms = clips[i];
        reads[i].timer_ms = timers[i];
        reads[i].margin = margins[i];
        reads[i].score = scores[i];
    }
    free(clips);
    free(timers);
    free(margins);
    free(scores);
    *out_len = n_clip;
    return reads;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeFit(
    JNIEnv *env,
    jclass cls,
    jlongArray clip_ms,
    jintArray timer_ms,
    jfloatArray margin,
    jfloatArray score,
    jint lap_time_ms,
    jint span_ms,
    jdouble frame_ms,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 24) {
        return 3;
    }
    jsize len = 0;
    HudRead *reads = pack_reads(env, clip_ms, timer_ms, margin, score, &len);
    if (reads == NULL) {
        return 3;
    }
    HudFitOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_fit(reads, (size_t)len, (int32_t)lap_time_ms, (int32_t)span_ms, (double)frame_ms, &result);
    free(reads);
    uint8_t packed[24];
    memset(packed, 0, sizeof(packed));
    put_u64(packed, (uint64_t)result.start_ms);
    put_f64(packed + 8, result.slope);
    put_f64(packed + 16, result.rms_residual_ms);
    (*env)->SetByteArrayRegion(env, out, 0, 24, (const jbyte *)packed);
    return (jint)status;
}

JNIEXPORT jint JNICALL Java_io_github_jlai403_lapcraft_core_hud_BloodHud_nativeVote(
    JNIEnv *env,
    jclass cls,
    jlongArray clip_ms,
    jintArray timer_ms,
    jfloatArray margin,
    jfloatArray score,
    jint lap_time_ms,
    jint span_ms,
    jdouble tolerance_ms,
    jdouble step_ms,
    jdouble start_min_ms,
    jint has_start_max,
    jdouble start_max_ms,
    jint has_min_margin,
    jfloat min_margin,
    jint drop_stalled,
    jbyteArray out
) {
    (void)cls;
    if (out == NULL || (*env)->GetArrayLength(env, out) < 40) {
        return 3;
    }
    jsize len = 0;
    HudRead *reads = pack_reads(env, clip_ms, timer_ms, margin, score, &len);
    if (reads == NULL) {
        return 3;
    }
    HudVoteOut result;
    memset(&result, 0, sizeof(result));
    int32_t status = lc_hud_vote(
        reads,
        (size_t)len,
        (int32_t)lap_time_ms,
        (int32_t)span_ms,
        (double)tolerance_ms,
        (double)step_ms,
        (double)start_min_ms,
        (int32_t)has_start_max,
        (double)start_max_ms,
        (int32_t)has_min_margin,
        (float)min_margin,
        (int32_t)drop_stalled,
        &result
    );
    free(reads);
    uint8_t packed[40];
    memset(packed, 0, sizeof(packed));
    put_u64(packed, (uint64_t)result.start_ms);
    put_u64(packed + 8, result.inliers);
    put_u64(packed + 16, result.total);
    put_f64(packed + 24, result.rms_ms);
    put_f64(packed + 32, result.slope);
    (*env)->SetByteArrayRegion(env, out, 0, 40, (const jbyte *)packed);
    return (jint)status;
}
