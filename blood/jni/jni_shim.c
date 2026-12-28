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
