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

extern int64_t lc_tel_decrypt(const uint8_t *datagram, size_t len, uint8_t *out, size_t out_len);
extern int32_t lc_tel_decode_sample(const uint8_t *datagram, size_t len, int64_t received_at, SampleOut *out, uint8_t *reason, size_t reason_len);
extern int32_t lc_tel_parse(const uint8_t *decrypted, size_t len, int64_t received_at, SampleOut *out);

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
