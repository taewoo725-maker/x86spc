/* 만든이: KimTaeWoo */
/* 도와준이: Lee.J.H */
/* x86spc1000 - Copyright (C) 2026 Kim Taewoo. SPDX-License-Identifier: GPL-3.0-or-later (see LICENSE) */
#ifndef X86SPC_HOST_H
#define X86SPC_HOST_H
#include "../src/spcfront.h"
#include <stddef.h>
int  spc_host_init(SpcFront *m, const char *profile_dir, char *err, size_t errlen);
void spc_host_free(SpcFront *m);
#endif
