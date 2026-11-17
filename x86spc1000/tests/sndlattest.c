/* sndlattest (8.0.138) - 소리 목표 지연 규칙 시험 */
#include <stdio.h>
#include "../kernel/sndlat.h"
static int fails;
#define CHECK(c) do { if (!(c)) { printf("실패 줄 %d: %s\n", __LINE__, #c); fails++; } } while (0)
int main(void)
{
    const int ring = 4096, base = 1600, over_limit = ring - SNDLAT_OVER_MARGIN;
    /* 예전 방식: 상한 2800, 올림은 400씩 */
    CHECK(sndlat_max_target(ring, 0) == 2800);
    int t = base; for (int i = 0; i < 10; i++) t = sndlat_after_underrun(t, ring, 0);
    CHECK(t == 2800);
    CHECK(sndlat_after_overflow(2800, base, 0) == 2800);
    /* 새 방식: 상한 = 3840-800-480 = 2560, 한 프레임 쓴 뒤에도 10 ms 여유 */
    int cap = sndlat_max_target(ring, 1);
    CHECK(cap == 2560);
    CHECK(cap + SNDLAT_FRAME_NOMINAL + SNDLAT_SAFETY <= over_limit);
    t = base; for (int i = 0; i < 10; i++) { t = sndlat_after_underrun(t, ring, 1); CHECK(t <= cap); }
    CHECK(t == cap);
    CHECK(sndlat_after_underrun(2800, ring, 1) == cap);          /* 상한 밖 값은 상한으로 */
    CHECK(sndlat_after_overflow(2560, base, 1) == 2160);
    CHECK(sndlat_after_overflow(1700, base, 1) == base);         /* base 아래로 안 내려감 */
    CHECK(sndlat_after_overflow(base, base, 1) == base);
    /* 작은 링에서도 상한이 음수가 되지 않는 값은 아님 → 부르는 쪽은 4096 고정 */
    if (fails) { printf("sndlattest 실패 %d\n", fails); return 1; }
    printf("sndlattest 통과\n");
    return 0;
}
