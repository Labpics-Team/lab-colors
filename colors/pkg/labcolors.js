/* @ts-self-types="./labcolors.d.ts" */
import { bindingFailure, captureMaterialPorts, certificateError, certificateProjection, copyOutputRgb, copyOutputTable, diagnosticColor, diagnosticConstraint, diagnosticDomain, diagnosticFieldCase, diagnosticSubject, diagnosticTarget, diagnosticTonalHierarchy, diagnosticWitness, diagnosticsProjection, emptyDiagnosticCases, programError, programFailure, rendererPixels, reportAccepted, reportArrayFreeze, reportArrayPush, reportArray, reportCell, reportCleanliness, reportContrastOrder, reportDomainAbsent, reportFieldWitness, reportField, reportGradientEvent, reportGradientRegion, reportGradientStop, reportLightnessOrder, reportPixelRegion, reportPixel, reportProjection, reportReferenceCapacity, reportReferenceCase, reportReferenceSelection, reportRejected, reportScenario, reportSelectionComponent, reportSeparation, reportSummary, reportTonalHierarchy, snapshotRendererPixels } from './snippets/labcolors-wasm-a33565ca7d95e2e2/inline0.js';


export class AttachedMaterializationAuthority {
    static __wrap(ptr) {
        const obj = Object.create(AttachedMaterializationAuthority.prototype);
        obj.__wbg_ptr = ptr;
        AttachedMaterializationAuthorityFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        AttachedMaterializationAuthorityFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_attachedmaterializationauthority_free(ptr, 0);
    }
    /**
     * @returns {bigint}
     */
    bindingEpoch() {
        const ret = wasm.attachedmaterializationauthority_bindingEpoch(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {Uint8Array}
     */
    contentIdentity() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_contentIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {Uint8Array}
     */
    contextIdentity() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_contextIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    occurrence() {
        const ret = wasm.attachedmaterializationauthority_occurrence(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    outputOpacity() {
        const ret = wasm.attachedmaterializationauthority_outputOpacity(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {Uint8Array}
     */
    outputRgb() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_outputRgb(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    outputSlot() {
        const ret = wasm.attachedmaterializationauthority_outputSlot(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {string}
     */
    physicalIdentity() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_physicalIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {number}
     */
    presentationRoot() {
        const ret = wasm.attachedmaterializationauthority_presentationRoot(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {string}
     */
    rendererProvenance() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_rendererProvenance(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {bigint}
     */
    revision() {
        const ret = wasm.attachedmaterializationauthority_revision(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {bigint}
     */
    sinkSequence() {
        const ret = wasm.attachedmaterializationauthority_sinkSequence(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {Uint8Array}
     */
    terminalCompositeRgb() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.attachedmaterializationauthority_terminalCompositeRgb(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) AttachedMaterializationAuthority.prototype[Symbol.dispose] = AttachedMaterializationAuthority.prototype.free;

export class ColorPixelArea {
    static __wrap(ptr) {
        const obj = Object.create(ColorPixelArea.prototype);
        obj.__wbg_ptr = ptr;
        ColorPixelAreaFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ColorPixelAreaFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_colorpixelarea_free(ptr, 0);
    }
    /**
     * @returns {ColorPixelAxis}
     */
    correspondence() {
        const ret = wasm.colorpixelarea_correspondence(this.__wbg_ptr);
        return ColorPixelAxis.__wrap(ret);
    }
    /**
     * @param {ColorPixelAxis} axis
     * @returns {ColorPixelArea}
     */
    onAxis(axis) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(axis, ColorPixelAxis);
            wasm.colorpixelarea_onAxis(retptr, this.__wbg_ptr, axis.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelArea.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) ColorPixelArea.prototype[Symbol.dispose] = ColorPixelArea.prototype.free;

export class ColorPixelAxis {
    static __wrap(ptr) {
        const obj = Object.create(ColorPixelAxis.prototype);
        obj.__wbg_ptr = ptr;
        ColorPixelAxisFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ColorPixelAxisFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_colorpixelaxis_free(ptr, 0);
    }
}
if (Symbol.dispose) ColorPixelAxis.prototype[Symbol.dispose] = ColorPixelAxis.prototype.free;

export class ColorPixelCoverage {
    static __wrap(ptr) {
        const obj = Object.create(ColorPixelCoverage.prototype);
        obj.__wbg_ptr = ptr;
        ColorPixelCoverageFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ColorPixelCoverageFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_colorpixelcoverage_free(ptr, 0);
    }
    /**
     * @param {number} x
     * @param {number} y
     * @returns {number | undefined}
     */
    alphaAt(x, y) {
        const ret = wasm.colorpixelcoverage_alphaAt(this.__wbg_ptr, x, y);
        return ret === 0xFFFFFF ? undefined : ret;
    }
    /**
     * @returns {Uint8Array}
     */
    copyAlpha8() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelcoverage_copyAlpha8(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} x
     * @param {number} y
     * @param {number} width
     * @param {number} height
     * @param {Uint8Array} input
     * @returns {ColorPixelCoverage}
     */
    patchAlpha8(x, y, width, height, input) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelcoverage_patchAlpha8(retptr, this.__wbg_ptr, x, y, width, height, addBorrowedObject(input));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelCoverage.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
}
if (Symbol.dispose) ColorPixelCoverage.prototype[Symbol.dispose] = ColorPixelCoverage.prototype.free;

export class ColorPixelGrid {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ColorPixelGridFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_colorpixelgrid_free(ptr, 0);
    }
    /**
     * @param {Uint8Array} input
     * @returns {ColorPixelCoverage}
     */
    alpha8(input) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_alpha8(retptr, this.__wbg_ptr, addBorrowedObject(input));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelCoverage.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {Uint8Array} bytes
     * @returns {ColorPixelArea}
     */
    mask(bytes) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_mask(retptr, this.__wbg_ptr, addBorrowedObject(bytes));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelArea.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {number} x
     * @param {number} y
     * @param {number} width
     * @param {number} height
     */
    constructor(x, y, width, height) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_new(retptr, addHeapObject(x), addHeapObject(y), addHeapObject(width), addHeapObject(height));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            this.__wbg_ptr = r0;
            ColorPixelGridFinalization.register(this, this.__wbg_ptr, this);
            return this;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {Uint8Array} solids
     * @returns {RegisteredPixelInputs}
     */
    observation(solids) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_observation(retptr, this.__wbg_ptr, addBorrowedObject(solids));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return RegisteredPixelInputs.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {Int32Array} xy
     * @returns {ColorPixelArea}
     */
    points(xy) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_points(retptr, this.__wbg_ptr, addBorrowedObject(xy));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelArea.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {number} x
     * @param {number} y
     * @param {number} width
     * @param {number} height
     * @returns {ColorPixelArea}
     */
    rectangle(x, y, width, height) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_rectangle(retptr, this.__wbg_ptr, addHeapObject(x), addHeapObject(y), addHeapObject(width), addHeapObject(height));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelArea.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {Uint8Array} rgba
     * @returns {ColorPixelPlane}
     */
    rgba8(rgba) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelgrid_rgba8(retptr, this.__wbg_ptr, addBorrowedObject(rgba));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelPlane.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
}
if (Symbol.dispose) ColorPixelGrid.prototype[Symbol.dispose] = ColorPixelGrid.prototype.free;

export class ColorPixelPlane {
    static __wrap(ptr) {
        const obj = Object.create(ColorPixelPlane.prototype);
        obj.__wbg_ptr = ptr;
        ColorPixelPlaneFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ColorPixelPlaneFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_colorpixelplane_free(ptr, 0);
    }
    /**
     * @returns {Uint8Array}
     */
    copyRgba8() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelplane_copyRgba8(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} x
     * @param {number} y
     * @param {number} width
     * @param {number} height
     * @param {Uint8Array} rgba
     * @returns {ColorPixelPlane}
     */
    patchRgba8(x, y, width, height, rgba) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.colorpixelplane_patchRgba8(retptr, this.__wbg_ptr, x, y, width, height, addBorrowedObject(rgba));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ColorPixelPlane.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
}
if (Symbol.dispose) ColorPixelPlane.prototype[Symbol.dispose] = ColorPixelPlane.prototype.free;

export class ProgramAttachedRender {
    static __wrap(ptr) {
        const obj = Object.create(ProgramAttachedRender.prototype);
        obj.__wbg_ptr = ptr;
        ProgramAttachedRenderFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ProgramAttachedRenderFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_programattachedrender_free(ptr, 0);
    }
    /**
     * @returns {bigint}
     */
    bindingEpoch() {
        const ret = wasm.programattachedrender_bindingEpoch(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {Uint8Array}
     */
    contentIdentity() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedrender_contentIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {Uint8Array}
     */
    contextIdentity() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedrender_contextIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    occurrence() {
        const ret = wasm.programattachedrender_occurrence(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    outputOpacity() {
        const ret = wasm.programattachedrender_outputOpacity(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {Uint8Array}
     */
    outputRgb() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedrender_outputRgb(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    outputSlot() {
        const ret = wasm.programattachedrender_outputSlot(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {string}
     */
    physicalIdentity() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedrender_physicalIdentity(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @returns {number}
     */
    presentationRoot() {
        const ret = wasm.programattachedrender_presentationRoot(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {bigint}
     */
    revision() {
        const ret = wasm.programattachedrender_revision(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {number}
     */
    sinkOutput() {
        const ret = wasm.programattachedrender_sinkOutput(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {bigint}
     */
    sinkSequence() {
        const ret = wasm.programattachedrender_sinkSequence(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * @returns {Uint8Array | undefined}
     */
    terminalCompositeRgb() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedrender_terminalCompositeRgb(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            let v1;
            if (r0 !== 0) {
                v1 = getArrayU8FromWasm0(r0, r1).slice();
                wasm.__wbindgen_export5(r0, r1 * 1, 1);
            }
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) ProgramAttachedRender.prototype[Symbol.dispose] = ProgramAttachedRender.prototype.free;

export class ProgramAttachedSnapshot {
    static __wrap(ptr) {
        const obj = Object.create(ProgramAttachedSnapshot.prototype);
        obj.__wbg_ptr = ptr;
        ProgramAttachedSnapshotFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ProgramAttachedSnapshotFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_programattachedsnapshot_free(ptr, 0);
    }
    /**
     * Независимая JS-копия outputs: строки `[slot, red, green, blue, opacity]`
     * в порядке поштучных геттеров. Состояние snapshot не меняется.
     * @returns {Float64Array}
     */
    copyOutputTable() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedsnapshot_copyOutputTable(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {boolean}
     */
    hasRender() {
        const ret = wasm.programattachedsnapshot_hasRender(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    outputCount() {
        const ret = wasm.programattachedsnapshot_outputCount(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} index
     * @returns {number}
     */
    outputOpacity(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedsnapshot_outputOpacity(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getFloat64(retptr + 8 * 0, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            return r0;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} index
     * @returns {Uint8Array}
     */
    outputRgb(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedsnapshot_outputRgb(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            var v1 = getArrayU8FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} index
     * @returns {number}
     */
    outputSlot(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedsnapshot_outputSlot(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 >>> 0;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {ProgramAttachedRender | undefined}
     */
    render() {
        const ret = wasm.programattachedsnapshot_render(this.__wbg_ptr);
        return ret === 0 ? undefined : ProgramAttachedRender.__wrap(ret);
    }
    /**
     * @returns {string}
     */
    get state() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachedsnapshot_state(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) ProgramAttachedSnapshot.prototype[Symbol.dispose] = ProgramAttachedSnapshot.prototype.free;

export class ProgramAttachment {
    static __wrap(ptr) {
        const obj = Object.create(ProgramAttachment.prototype);
        obj.__wbg_ptr = ptr;
        ProgramAttachmentFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ProgramAttachmentFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_programattachment_free(ptr, 0);
    }
    /**
     * Потребляет attachment только после подтверждения внешнего revoke caller-ом.
     * @param {boolean} confirmed
     */
    dispose(confirmed) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachment_dispose(retptr, this.__wbg_ptr, addHeapObject(confirmed));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            if (r1) {
                throw takeObject(r0);
            }
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Допускает authority только из текущего committed head attachment.
     * @returns {AttachedMaterializationAuthority}
     */
    materializationAuthority() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachment_materializationAuthority(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return AttachedMaterializationAuthority.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Проверяет переданные caller-ом revision, identity и epoch против current head.
     * @param {bigint} revision
     * @param {Uint8Array} content_identity
     * @param {bigint} binding_epoch
     * @returns {AttachedMaterializationAuthority}
     */
    materializationAuthorityFor(revision, content_identity, binding_epoch) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(content_identity, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            wasm.programattachment_materializationAuthorityFor(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, addHeapObject(binding_epoch));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return AttachedMaterializationAuthority.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Атомарно применяет observed revision через host sink.
     * @param {bigint} revision
     * @param {Uint32Array} scenario_ids
     * @param {Uint8Array} surfaces
     * @param {number} surface_count
     * @returns {ProgramAttachedSnapshot}
     */
    updateObserved(revision, scenario_ids, surfaces, surface_count) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(scenario_ids, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            wasm.programattachment_updateObserved(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, addHeapObject(surface_count));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramAttachedSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Атомарно отзывает owned sink для недоступной revision.
     * @param {bigint} revision
     * @param {number} reason_id
     * @returns {ProgramAttachedSnapshot}
     */
    updateUnknown(revision, reason_id) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programattachment_updateUnknown(retptr, this.__wbg_ptr, addHeapObject(revision), addHeapObject(reason_id));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramAttachedSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) ProgramAttachment.prototype[Symbol.dispose] = ProgramAttachment.prototype.free;

/**
 * Публичный runtime одного скомпилированного Program.
 */
export class ProgramRuntime {
    static __wrap(ptr) {
        const obj = Object.create(ProgramRuntime.prototype);
        obj.__wbg_ptr = ptr;
        ProgramRuntimeFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ProgramRuntimeFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_programruntime_free(ptr, 0);
    }
    /**
     * Keep the opaque reference and the joint paint proposals from both ready reports.
     * prepare receives an owned, constrained ProgramRuntime and the current opacity ports.
     * @param {any} width
     * @param {any} height
     * @param {Uint8Array | Uint8ClampedArray} rgba
     * @param {ProgramSnapshot} authored
     * @param {ProgramSnapshot} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {boolean} same_viewing_context
     * @param {Function} prepare
     * @returns {RasterReference | undefined}
     */
    captureCompositionReference(width, height, rgba, authored, ordinary, observed, same_viewing_context, prepare) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(authored, ProgramSnapshot);
            _assertClass(ordinary, ProgramSnapshot);
            wasm.programruntime_captureCompositionReference(retptr, this.__wbg_ptr, addHeapObject(width), addHeapObject(height), addHeapObject(rgba), authored.__wbg_ptr, ordinary.__wbg_ptr, isLikeNone(observed) ? 0 : addHeapObject(observed), same_viewing_context, addHeapObject(prepare));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 === 0 ? undefined : RasterReference.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {any} width
     * @param {any} height
     * @param {Uint8Array} rgba
     * @returns {RasterReference | undefined}
     */
    captureRasterReference(width, height, rgba) {
        const ptr0 = passArray8ToWasm0(rgba, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.programruntime_captureRasterReference(this.__wbg_ptr, addHeapObject(width), addHeapObject(height), ptr0, len0);
        return ret === 0 ? undefined : RasterReference.__wrap(ret);
    }
    /**
     * Stream one author's readback and all still-possible frames at the same byte.
     * @param {boolean} has_paints
     * @param {boolean} same_view
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @returns {Array<any>}
     */
    compareMaterialRasters(has_paints, same_view, observed, prepare, draw) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_compareMaterialRasters(retptr, this.__wbg_ptr, has_paints, same_view, ptr0, len0, addBorrowedObject(prepare), addBorrowedObject(draw));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Open a private trial over the accepted graph. Each pair is a stable
     * target id and its packed RGB24 pigment; all material ports retain their ids.
     * @param {Uint32Array} pigments
     * @returns {ProgramRuntime | undefined}
     */
    compositionTrial(pigments) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(pigments, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            wasm.programruntime_compositionTrial(retptr, this.__wbg_ptr, ptr0, len0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 === 0 ? undefined : ProgramRuntime.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Additionally fix one nominal visible RGB on a declared occurrence.
     * @param {Uint32Array} pigments
     * @param {Uint32Array | null} [visible]
     * @returns {ProgramRuntime | undefined}
     */
    compositionTrialWithVisible(pigments, visible) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(pigments, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(visible) ? 0 : passArray32ToWasm0(visible, wasm.__wbindgen_export);
            var len1 = WASM_VECTOR_LEN;
            wasm.programruntime_compositionTrialWithVisible(retptr, this.__wbg_ptr, ptr0, len0, ptr1, len1);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 === 0 ? undefined : ProgramRuntime.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Source-over stacks and pigment slots come from the same lowered graph.
     * Each physically compatible structure gets a joint V3 preparation.
     * @param {boolean} reference_ready
     * @param {boolean} ordinary_ready
     * @param {Float64Array | null | undefined} observed
     * @param {Function} read
     * @param {Array<any>} registration
     * @param {Function} prepare
     * @returns {Array<any>}
     */
    matchSourceOver(reference_ready, ordinary_ready, observed, read, registration, prepare) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_matchSourceOver(retptr, this.__wbg_ptr, reference_ready, ordinary_ready, ptr0, len0, addBorrowedObject(read), addBorrowedObject(registration), addBorrowedObject(prepare));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * The prepare callback receives material ports, source pigment pins and the optional
     * exact visible pin. Stable opaque handles identify identical physical assignments.
     * A fresh handle may instead define its full ordered Float64Array of paints and
     * material inputs at Symbol.for("@labpics/colors.physical-paint-rows.v1").
     * @param {string} field
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @returns {Array<any>}
     */
    preferCleanerComposition(field, ordinary, observed, prepare, draw) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passStringToWasm0(field, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            const len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len1 = WASM_VECTOR_LEN;
            wasm.programruntime_preferCleanerComposition(retptr, this.__wbg_ptr, ptr0, len0, addHeapObject(ordinary), ptr1, len1, addBorrowedObject(prepare), addBorrowedObject(draw));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Draws may return Promises for pixels supplied by another renderer thread.
     * With include_image=false, returns only the frame, decision and two RGB reports.
     * @param {string} field
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @param {boolean | null} [include_image]
     * @returns {Promise<any>}
     */
    preferCleanerCompositionAsync(field, ordinary, observed, prepare, draw, include_image) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passStringToWasm0(field, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            const len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len1 = WASM_VECTOR_LEN;
            wasm.programruntime_preferCleanerCompositionAsync(retptr, this.__wbg_ptr, ptr0, len0, addHeapObject(ordinary), ptr1, len1, addHeapObject(prepare), addHeapObject(draw), isLikeNone(include_image) ? 0xFFFFFF : include_image ? 1 : 0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Selects an actual renderer input. JS retains the ordinary input and
     * returns that same object when a trial supplies the same visible paints.
     * @param {string} field
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @returns {Array<any>}
     */
    preferCleanerMaterial(field, ordinary, observed, prepare, draw) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passStringToWasm0(field, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            const len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len1 = WASM_VECTOR_LEN;
            wasm.programruntime_preferCleanerMaterial(retptr, this.__wbg_ptr, ptr0, len0, addHeapObject(ordinary), ptr1, len1, addBorrowedObject(prepare), addBorrowedObject(draw));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {RasterReference} reference
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @param {Array<any> | null} [reference_paints]
     * @returns {Array<any>}
     */
    preferReferenceComposition(reference, ordinary, observed, prepare, draw, reference_paints) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(reference, RasterReference);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_preferReferenceComposition(retptr, this.__wbg_ptr, reference.__wbg_ptr, addHeapObject(ordinary), ptr0, len0, addBorrowedObject(prepare), addBorrowedObject(draw), isLikeNone(reference_paints) ? 0 : addHeapObject(reference_paints));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Returns the same selection tuple as preferCleanerCompositionAsync.
     * @param {RasterReference} reference
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @param {Array<any> | null} [reference_paints]
     * @param {boolean | null} [include_image]
     * @returns {Promise<any>}
     */
    preferReferenceCompositionAsync(reference, ordinary, observed, prepare, draw, reference_paints, include_image) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(reference, RasterReference);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_preferReferenceCompositionAsync(retptr, this.__wbg_ptr, reference.__wbg_ptr, addHeapObject(ordinary), ptr0, len0, addHeapObject(prepare), addHeapObject(draw), isLikeNone(reference_paints) ? 0 : addHeapObject(reference_paints), isLikeNone(include_image) ? 0xFFFFFF : include_image ? 1 : 0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {RasterReference} reference
     * @param {any} ordinary
     * @param {Float64Array | null | undefined} observed
     * @param {Function} prepare
     * @param {Function} draw
     * @returns {Array<any>}
     */
    preferReferenceMaterial(reference, ordinary, observed, prepare, draw) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(reference, RasterReference);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_preferReferenceMaterial(retptr, this.__wbg_ptr, reference.__wbg_ptr, addHeapObject(ordinary), ptr0, len0, addBorrowedObject(prepare), addBorrowedObject(draw));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Evaluate all declared gradient inputs with the coordinate grouping of this observation.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {Uint32Array} inputs
     * @param {Uint32Array} coordinate_inputs
     * @param {Uint32Array} offsets
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot}
     */
    updateCoordinateGradients(revision, surfaces, inputs, coordinate_inputs, offsets, positions, colors, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray32ToWasm0(inputs, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray32ToWasm0(coordinate_inputs, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            const ptr3 = passArray32ToWasm0(offsets, wasm.__wbindgen_export);
            const len3 = WASM_VECTOR_LEN;
            const ptr4 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len4 = WASM_VECTOR_LEN;
            const ptr5 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len5 = WASM_VECTOR_LEN;
            var ptr6 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len6 = WASM_VECTOR_LEN;
            var ptr7 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len7 = WASM_VECTOR_LEN;
            wasm.programruntime_updateCoordinateGradients(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4, ptr5, len5, ptr6, len6, ptr7, len7);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Ask the host to accept the whole composition at once.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {Uint32Array} inputs
     * @param {Uint32Array} coordinate_inputs
     * @param {Uint32Array} offsets
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    updateCoordinateGradientsWith(revision, surfaces, inputs, coordinate_inputs, offsets, positions, colors, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray32ToWasm0(inputs, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray32ToWasm0(coordinate_inputs, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            const ptr3 = passArray32ToWasm0(offsets, wasm.__wbindgen_export);
            const len3 = WASM_VECTOR_LEN;
            const ptr4 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len4 = WASM_VECTOR_LEN;
            const ptr5 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len5 = WASM_VECTOR_LEN;
            var ptr6 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len6 = WASM_VECTOR_LEN;
            var ptr7 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len7 = WASM_VECTOR_LEN;
            wasm.programruntime_updateCoordinateGradientsWith(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4, ptr5, len5, addBorrowedObject(accept), ptr6, len6, ptr7, len7);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * One opaque affine source over the complete normalized interval.
     * Core derives coverage; no support samples are supplied by JavaScript.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {number} varying_input
     * @param {Uint8Array} from
     * @param {Uint8Array} to
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot}
     */
    updateDeclaredField(revision, surfaces, varying_input, from, to, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(from, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray8ToWasm0(to, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len3 = WASM_VECTOR_LEN;
            var ptr4 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len4 = WASM_VECTOR_LEN;
            wasm.programruntime_updateDeclaredField(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, addHeapObject(varying_input), ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Prepares the model without publishing it until the host explicitly accepts.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {number} varying_input
     * @param {Uint8Array} from
     * @param {Uint8Array} to
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    updateDeclaredFieldWith(revision, surfaces, varying_input, from, to, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(from, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray8ToWasm0(to, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len3 = WASM_VECTOR_LEN;
            var ptr4 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len4 = WASM_VECTOR_LEN;
            wasm.programruntime_updateDeclaredFieldWith(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, addHeapObject(varying_input), ptr1, len1, ptr2, len2, addBorrowedObject(accept), ptr3, len3, ptr4, len4);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * One continuous opaque gradient with strictly increasing authored positions.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {number} varying_input
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot}
     */
    updateGradient(revision, surfaces, varying_input, positions, colors, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len3 = WASM_VECTOR_LEN;
            var ptr4 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len4 = WASM_VECTOR_LEN;
            wasm.programruntime_updateGradient(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, addHeapObject(varying_input), ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Prepare one composition for the entire gradient, then ask the host to accept it.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {number} varying_input
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    updateGradientWith(revision, surfaces, varying_input, positions, colors, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len3 = WASM_VECTOR_LEN;
            var ptr4 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len4 = WASM_VECTOR_LEN;
            wasm.programruntime_updateGradientWith(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, addHeapObject(varying_input), ptr1, len1, ptr2, len2, addBorrowedObject(accept), ptr3, len3, ptr4, len4);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Multiple independent gradients, each with its own normalized coordinate.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {Uint32Array} inputs
     * @param {Uint32Array} offsets
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot}
     */
    updateIndependentGradients(revision, surfaces, inputs, offsets, positions, colors, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray32ToWasm0(inputs, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray32ToWasm0(offsets, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            const ptr3 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len3 = WASM_VECTOR_LEN;
            const ptr4 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len4 = WASM_VECTOR_LEN;
            var ptr5 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len5 = WASM_VECTOR_LEN;
            var ptr6 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len6 = WASM_VECTOR_LEN;
            wasm.programruntime_updateIndependentGradients(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4, ptr5, len5, ptr6, len6);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * All modeled surfaces and paints are offered in one prepare/commit.
     * @param {bigint} revision
     * @param {Uint8Array} surfaces
     * @param {Uint32Array} inputs
     * @param {Uint32Array} offsets
     * @param {Float64Array} positions
     * @param {Uint8Array} colors
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null | undefined} opacities
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    updateIndependentGradientsWith(revision, surfaces, inputs, offsets, positions, colors, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray32ToWasm0(inputs, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            const ptr2 = passArray32ToWasm0(offsets, wasm.__wbindgen_export);
            const len2 = WASM_VECTOR_LEN;
            const ptr3 = passArrayF64ToWasm0(positions, wasm.__wbindgen_export);
            const len3 = WASM_VECTOR_LEN;
            const ptr4 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len4 = WASM_VECTOR_LEN;
            var ptr5 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len5 = WASM_VECTOR_LEN;
            var ptr6 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len6 = WASM_VECTOR_LEN;
            wasm.programruntime_updateIndependentGradientsWith(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, ptr2, len2, ptr3, len3, ptr4, len4, addBorrowedObject(accept), ptr5, len5, ptr6, len6);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Атомарный observed update. `surfaces` — row-major
     * `scenario_ids.len() × surface_count × 3` bytes.
     * @param {bigint} revision
     * @param {Uint32Array} scenario_ids
     * @param {Uint8Array} surfaces
     * @param {number} surface_count
     * @param {Float64Array | null} [opacities]
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot}
     */
    updateObserved(revision, scenario_ids, surfaces, surface_count, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(scenario_ids, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            var ptr2 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len3 = WASM_VECTOR_LEN;
            wasm.programruntime_updateObserved(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, addHeapObject(surface_count), ptr2, len2, ptr3, len3);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * One rectangular device region `[x,y,width,height]`, sorted schema slots and contiguous RGBA8 planes.
     * @param {bigint} revision
     * @param {Float64Array} region
     * @param {Uint8Array} solids
     * @param {Uint32Array} plane_slots
     * @param {Uint8Array} rgba
     * @param {Float64Array | null} [opacities]
     * @returns {ProgramSnapshot}
     */
    updateObservedPixels(revision, region, solids, plane_slots, rgba, opacities) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            var ptr0 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_updateObservedPixels(retptr, this.__wbg_ptr, addHeapObject(revision), addBorrowedObject(region), addBorrowedObject(solids), addBorrowedObject(plane_slots), addBorrowedObject(rgba), ptr0, len0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * The consumer accepts or refuses the complete observed revision and its selected paints.
     * @param {bigint} revision
     * @param {Float64Array} region
     * @param {Uint8Array} solids
     * @param {Uint32Array} plane_slots
     * @param {Uint8Array} rgba
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null} [opacities]
     * @returns {ProgramSnapshot | undefined}
     */
    updateObservedPixelsWith(revision, region, solids, plane_slots, rgba, accept, opacities) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            var ptr0 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.programruntime_updateObservedPixelsWith(retptr, this.__wbg_ptr, addHeapObject(revision), addBorrowedObject(region), addBorrowedObject(solids), addBorrowedObject(plane_slots), addBorrowedObject(rgba), addBorrowedObject(accept), ptr0, len0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * Готовит один owned-снимок, затем синхронно вызывает `accept(snapshot)`.
     * `true` принимает ревизию и возвращает тот же снимок; `false` возвращает
     * undefined. Ошибка callback оставляет прежнюю ревизию и пробрасывается.
     * Callback владеет переданным снимком и атомарностью своих внешних записей.
     * @param {bigint} revision
     * @param {Uint32Array} scenario_ids
     * @param {Uint8Array} surfaces
     * @param {number} surface_count
     * @param {(snapshot: ProgramSnapshot) => boolean} accept
     * @param {Float64Array | null} [opacities]
     * @param {"quality" | "first-frame"} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    updateObservedWith(revision, scenario_ids, surfaces, surface_count, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(scenario_ids, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(surfaces, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            var ptr2 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len2 = WASM_VECTOR_LEN;
            var ptr3 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len3 = WASM_VECTOR_LEN;
            wasm.programruntime_updateObservedWith(retptr, this.__wbg_ptr, addHeapObject(revision), ptr0, len0, ptr1, len1, addHeapObject(surface_count), addBorrowedObject(accept), ptr2, len2, ptr3, len3);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            heap[stack_pointer++] = undefined;
        }
    }
    /**
     * @param {bigint} revision
     * @param {number} reason_id
     * @returns {ProgramSnapshot}
     */
    updateUnknown(revision, reason_id) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programruntime_updateUnknown(retptr, this.__wbg_ptr, addHeapObject(revision), addHeapObject(reason_id));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return ProgramSnapshot.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Prepare an independent epoch with changed authored RGB anchors.
     * @param {Uint32Array} targets
     * @param {Uint8Array} colors
     * @returns {ProgramRuntime | undefined}
     */
    withAnchors(targets, colors) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            const ptr0 = passArray32ToWasm0(targets, wasm.__wbindgen_export);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passArray8ToWasm0(colors, wasm.__wbindgen_export);
            const len1 = WASM_VECTOR_LEN;
            wasm.programruntime_withAnchors(retptr, this.__wbg_ptr, ptr0, len0, ptr1, len1);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 === 0 ? undefined : ProgramRuntime.__wrap(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) ProgramRuntime.prototype[Symbol.dispose] = ProgramRuntime.prototype.free;

/**
 * Owned snapshot одного Program update.
 */
export class ProgramSnapshot {
    static __wrap(ptr) {
        const obj = Object.create(ProgramSnapshot.prototype);
        obj.__wbg_ptr = ptr;
        ProgramSnapshotFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        ProgramSnapshotFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_programsnapshot_free(ptr, 0);
    }
    /**
     * Копирует финальный отчёт Ready-снимка; вне Ready возвращает null.
     * @returns {ProgramAssessmentReportV1 | null}
     */
    assessmentReport() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_assessmentReport(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Копирует только сводку профиля; отсутствие текущего Ready даёт null.
     * @returns {ProgramCleanlinessAssessmentV1 | null}
     */
    cleanlinessAssessment() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_cleanlinessAssessment(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Независимая JS-копия outputs: строки `[slot, red, green, blue, opacity]`
     * в порядке поштучных геттеров. Состояние snapshot не меняется.
     * @returns {Float64Array}
     */
    copyOutputTable() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_copyOutputTable(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Копирует typed attempt witness текущего Unsatisfied/Incomplete; иначе null.
     * @returns {ProgramDiagnosticsV1 | null}
     */
    diagnostics() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_diagnostics(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Scope is preserved on positive and negative declared-field results.
     * @returns {ProgramFieldAssessmentV1 | null}
     */
    fieldAssessment() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_fieldAssessment(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Individual nominal domains. No shared spatial coordinate is implied.
     * @returns {ReadonlyArray<ProgramFieldAssessmentV1>}
     */
    fieldAssessments() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_fieldAssessments(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {Readonly<{x: number; y: number; width: number; height: number}> | null}
     */
    locatedPixelRegion() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_locatedPixelRegion(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Material byte for a physical row of a bound coordinate.
     * @param {number} case_index
     * @returns {number | undefined}
     */
    materialByteAt(case_index) {
        const ret = wasm.programsnapshot_materialByteAt(this.__wbg_ptr, case_index);
        return ret === 0xFFFFFF ? undefined : ret;
    }
    /**
     * Physical extent of the supplied pixel observations on this revision.
     * @returns {Readonly<{x: number; y: number; width: number; height: number}> | null}
     */
    observedPixelRegion() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_observedPixelRegion(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Original index in diagnostics.witness.violations. Unlocated violations return null.
     * @param {number} violation
     * @returns {Readonly<{x: number; y: number}> | null}
     */
    observedPixelWitness(violation) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_observedPixelWitness(retptr, this.__wbg_ptr, addHeapObject(violation));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * A hard-valid assignment can be ready while optimization remains unfinished.
     * @returns {"exact" | "unfinished" | undefined}
     */
    get optimality() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_optimality(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            let v1;
            if (r0 !== 0) {
                v1 = getStringFromWasm0(r0, r1).slice();
                wasm.__wbindgen_export5(r0, r1 * 1, 1);
            }
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    outputCount() {
        const ret = wasm.programsnapshot_outputCount(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {number} index
     * @returns {number}
     */
    outputOpacity(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_outputOpacity(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getFloat64(retptr + 8 * 0, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            return r0;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} index
     * @returns {Uint8Array}
     */
    outputRgb(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_outputRgb(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} index
     * @returns {number}
     */
    outputSlot(index) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_outputSlot(retptr, this.__wbg_ptr, addHeapObject(index));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return r0 >>> 0;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {any} violation
     * @param {any} occurrence
     * @returns {Readonly<{x: number; y: number}> | null}
     */
    placedPixelWitness(violation, occurrence) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_placedPixelWitness(retptr, this.__wbg_ptr, addHeapObject(violation), addHeapObject(occurrence));
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {string | undefined}
     */
    get reason() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_reason(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            let v1;
            if (r0 !== 0) {
                v1 = getStringFromWasm0(r0, r1).slice();
                wasm.__wbindgen_export5(r0, r1 * 1, 1);
            }
            return v1;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * Копирует объяснение адаптации без остальных assessment cells; вне Ready — null.
     * @returns {ReadonlyArray<ProgramReferenceSelectionV1> | null}
     */
    referenceSelections() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_referenceSelections(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {bigint}
     */
    get revision() {
        const ret = wasm.programsnapshot_revision(this.__wbg_ptr);
        return BigInt.asUintN(64, ret);
    }
    /**
     * Compiled component policies from Core; outside Ready the report is absent.
     * @returns {ReadonlyArray<ProgramSelectionComponentV1> | null}
     */
    selectionComponents() {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_selectionComponents(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @returns {number}
     */
    get snapshotVersion() {
        const ret = wasm.programsnapshot_snapshotVersion(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * Lifecycle key; computed programs add unsatisfied and incomplete.
     * @returns {string}
     */
    get state() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.programsnapshot_state(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) ProgramSnapshot.prototype[Symbol.dispose] = ProgramSnapshot.prototype.free;

/**
 * Scoped driver: JavaScript renders only the proposals requested by Core.
 */
export class RasterChoice {
    static __wrap(ptr) {
        const obj = Object.create(RasterChoice.prototype);
        obj.__wbg_ptr = ptr;
        RasterChoiceFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        RasterChoiceFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_rasterchoice_free(ptr, 0);
    }
    /**
     * @returns {string}
     */
    action() {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.rasterchoice_action(retptr, this.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @param {boolean} same_viewing_context
     * @returns {string}
     */
    fieldRelation(same_viewing_context) {
        let deferred1_0;
        let deferred1_1;
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            wasm.rasterchoice_fieldRelation(retptr, this.__wbg_ptr, same_viewing_context);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            deferred1_0 = r0;
            deferred1_1 = r1;
            return getStringFromWasm0(r0, r1);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
            wasm.__wbindgen_export5(deferred1_0, deferred1_1, 1);
        }
    }
    /**
     * @param {any} width
     * @param {any} height
     * @param {Uint8Array} rgba
     */
    inspect(width, height, rgba) {
        const ptr0 = passArray8ToWasm0(rgba, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        wasm.rasterchoice_inspect(this.__wbg_ptr, addHeapObject(width), addHeapObject(height), ptr0, len0);
    }
    /**
     * Merge original external observations with one Core-selected tuple for the trial runtime.
     * @param {Float64Array | null} [observed]
     * @returns {Float64Array}
     */
    opacityTrial(observed) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            var ptr0 = isLikeNone(observed) ? 0 : passArrayF64ToWasm0(observed, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            wasm.rasterchoice_opacityTrial(retptr, this.__wbg_ptr, ptr0, len0);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
            if (r3) {
                throw takeObject(r2);
            }
            var v2 = getArrayF64FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 8, 8);
            return v2;
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    proposalLimit() {
        wasm.rasterchoice_proposalLimit(this.__wbg_ptr);
    }
    /**
     * @param {boolean} search_limit
     */
    refused(search_limit) {
        wasm.rasterchoice_refused(this.__wbg_ptr, search_limit);
    }
}
if (Symbol.dispose) RasterChoice.prototype[Symbol.dispose] = RasterChoice.prototype.free;

export class RasterReference {
    static __wrap(ptr) {
        const obj = Object.create(RasterReference.prototype);
        obj.__wbg_ptr = ptr;
        RasterReferenceFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        RasterReferenceFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_rasterreference_free(ptr, 0);
    }
    /**
     * @param {any} width
     * @param {any} height
     * @param {Uint8Array} rgba
     * @param {boolean} has_paints
     * @returns {RasterChoice}
     */
    start(width, height, rgba, has_paints) {
        const ptr0 = passArray8ToWasm0(rgba, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.rasterreference_start(this.__wbg_ptr, addHeapObject(width), addHeapObject(height), ptr0, len0, has_paints);
        return RasterChoice.__wrap(ret);
    }
}
if (Symbol.dispose) RasterReference.prototype[Symbol.dispose] = RasterReference.prototype.free;

export class RegisteredPixelInputs {
    static __wrap(ptr) {
        const obj = Object.create(RegisteredPixelInputs.prototype);
        obj.__wbg_ptr = ptr;
        RegisteredPixelInputsFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        RegisteredPixelInputsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_registeredpixelinputs_free(ptr, 0);
    }
    /**
     * @param {number} slot
     * @param {ColorPixelPlane} plane
     */
    bind(slot, plane) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(plane, ColorPixelPlane);
            wasm.registeredpixelinputs_bind(retptr, this.__wbg_ptr, addHeapObject(slot), plane.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            if (r1) {
                throw takeObject(r0);
            }
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} port
     * @param {ColorPixelCoverage} coverage
     */
    bindOpacity(port, coverage) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(coverage, ColorPixelCoverage);
            wasm.registeredpixelinputs_bindOpacity(retptr, this.__wbg_ptr, addHeapObject(port), coverage.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            if (r1) {
                throw takeObject(r0);
            }
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {number} occurrence
     * @param {ColorPixelArea} area
     */
    place(occurrence, area) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(area, ColorPixelArea);
            wasm.registeredpixelinputs_place(retptr, this.__wbg_ptr, addHeapObject(occurrence), area.__wbg_ptr);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            if (r1) {
                throw takeObject(r0);
            }
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
    /**
     * @param {ProgramRuntime} runtime
     * @param {bigint} revision
     * @param {Function | null} [accept]
     * @param {Float64Array | null} [opacities]
     * @param {string | null} [priority]
     * @returns {ProgramSnapshot | undefined}
     */
    update(runtime, revision, accept, opacities, priority) {
        try {
            const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
            _assertClass(runtime, ProgramRuntime);
            var ptr0 = isLikeNone(opacities) ? 0 : passArrayF64ToWasm0(opacities, wasm.__wbindgen_export);
            var len0 = WASM_VECTOR_LEN;
            var ptr1 = isLikeNone(priority) ? 0 : passStringToWasm0(priority, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len1 = WASM_VECTOR_LEN;
            wasm.registeredpixelinputs_update(retptr, this.__wbg_ptr, runtime.__wbg_ptr, addHeapObject(revision), isLikeNone(accept) ? 0 : addHeapObject(accept), ptr0, len0, ptr1, len1);
            var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
            var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
            var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
            if (r2) {
                throw takeObject(r1);
            }
            return takeObject(r0);
        } finally {
            wasm.__wbindgen_add_to_stack_pointer(16);
        }
    }
}
if (Symbol.dispose) RegisteredPixelInputs.prototype[Symbol.dispose] = RegisteredPixelInputs.prototype.free;

/**
 * Создаёт один публичный attachment и передаёт все внешние эффекты в `host`.
 * @param {Uint8Array} bytes
 * @param {number} stream_id
 * @param {number} output_slot
 * @param {number} sink_output
 * @param {number} presentation_root
 * @param {number} occurrence
 * @param {Function} host
 * @returns {ProgramAttachment}
 */
export function attachProgramWire(bytes, stream_id, output_slot, sink_output, presentation_root, occurrence, host) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        wasm.attachProgramWire(retptr, ptr0, len0, addHeapObject(stream_id), addHeapObject(output_slot), addHeapObject(sink_output), addHeapObject(presentation_root), addHeapObject(occurrence), addBorrowedObject(host));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return ProgramAttachment.__wrap(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
        heap[stack_pointer++] = undefined;
    }
}

/**
 * @param {any} width
 * @param {any} height
 * @param {Uint8Array} rgba
 * @returns {RasterReference | undefined}
 */
export function captureRasterReference(width, height, rgba) {
    const ptr0 = passArray8ToWasm0(rgba, wasm.__wbindgen_export);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.captureRasterReference(addHeapObject(width), addHeapObject(height), ptr0, len0);
    return ret === 0 ? undefined : RasterReference.__wrap(ret);
}

/**
 * @param {string} value
 * @returns {string | undefined}
 */
export function cleanlinessPresentationModel(value) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passStringToWasm0(value, wasm.__wbindgen_export, wasm.__wbindgen_export2);
        const len0 = WASM_VECTOR_LEN;
        wasm.cleanlinessPresentationModel(retptr, ptr0, len0);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        let v2;
        if (r0 !== 0) {
            v2 = getStringFromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 1, 1);
        }
        return v2;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Compatibility name for the same runtime returned by compileProgramWire.
 * @param {Uint8Array} bytes
 * @param {number} stream_id
 * @param {Uint32Array | null} [material_bindings]
 * @returns {ProgramRuntime}
 */
export function compileColorProgram(bytes, stream_id, material_bindings) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        var ptr1 = isLikeNone(material_bindings) ? 0 : passArray32ToWasm0(material_bindings, wasm.__wbindgen_export);
        var len1 = WASM_VECTOR_LEN;
        wasm.compileColorProgram(retptr, ptr0, len0, addHeapObject(stream_id), ptr1, len1);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return ProgramRuntime.__wrap(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Opens author-expanded material rows with the same spatial report budget as LCMF.
 * @param {Uint8Array} bytes
 * @param {number} stream_id
 * @returns {ProgramRuntime}
 */
export function compileExpandedMaterialProgram(bytes, stream_id) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        wasm.compileExpandedMaterialProgram(retptr, ptr0, len0, addHeapObject(stream_id));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return ProgramRuntime.__wrap(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Компилирует canonical Program wire bytes и создаёт одну runtime Session.
 * @param {Uint8Array} bytes
 * @param {number} stream_id
 * @returns {ProgramRuntime}
 */
export function compileProgramWire(bytes, stream_id) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        wasm.compileProgramWire(retptr, ptr0, len0, addHeapObject(stream_id));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return ProgramRuntime.__wrap(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Let a browser worker instantiate the already compiled module with its own memory.
 * @returns {WebAssembly.Module}
 */
export function compiledColorModule() {
    const ret = wasm.compiledColorModule();
    return takeObject(ret);
}

/**
 * Decodes untrusted certificate bytes into immutable metadata for inspection
 * only. The opaque body, producer capability, and admission state stay in
 * Core and are not projected to JavaScript.
 * @param {Uint8Array} bytes
 * @returns {any}
 */
export function decodeCertificateEnvelope(bytes) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        wasm.decodeCertificateEnvelope(retptr, ptr0, len0);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return takeObject(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Точная оценка WCAG 2.2 одной финальной пары sRGB8.
 * @param {string} foreground_hex
 * @param {string} background_hex
 * @param {string} criterion
 * @returns {Wcag22AssessmentV1}
 */
export function evaluateWcag22(foreground_hex, background_hex, criterion) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passStringToWasm0(foreground_hex, wasm.__wbindgen_export, wasm.__wbindgen_export2);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(background_hex, wasm.__wbindgen_export, wasm.__wbindgen_export2);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(criterion, wasm.__wbindgen_export, wasm.__wbindgen_export2);
        const len2 = WASM_VECTOR_LEN;
        wasm.evaluateWcag22(retptr, ptr0, len0, ptr1, len1, ptr2, len2);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return takeObject(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Выдаёт собственную копию байтов сертификата встроенного дескриптора исходников Core.
 * Идентичность и маркер создаёт Core; capability и состояние приёма остаются внутри.
 * @returns {Uint8Array}
 */
export function issueSourceCertificateEnvelope() {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.issueSourceCertificateEnvelope(retptr);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        var v1 = getArrayU8FromWasm0(r0, r1).slice();
        wasm.__wbindgen_export5(r0, r1 * 1, 1);
        return v1;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * @param {Uint8Array} rgb
 * @param {string} context
 * @returns {Float64Array}
 */
export function lcsFromSrgbValue(rgb, context) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        const ptr0 = passArray8ToWasm0(rgb, wasm.__wbindgen_export);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(context, wasm.__wbindgen_export, wasm.__wbindgen_export2);
        const len1 = WASM_VECTOR_LEN;
        wasm.lcsFromSrgbValue(retptr, ptr0, len0, ptr1, len1);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        var v3 = getArrayF64FromWasm0(r0, r1).slice();
        wasm.__wbindgen_export5(r0, r1 * 8, 8);
        return v3;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * @param {Array<any>} start
 * @param {Array<any>} end
 * @param {number} fraction
 * @returns {Float64Array}
 */
export function lcsInterpolateValue(start, end, fraction) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.lcsInterpolateValue(retptr, addBorrowedObject(start), addBorrowedObject(end), fraction);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        var v1 = getArrayF64FromWasm0(r0, r1).slice();
        wasm.__wbindgen_export5(r0, r1 * 8, 8);
        return v1;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
        heap[stack_pointer++] = undefined;
        heap[stack_pointer++] = undefined;
    }
}

/**
 * @param {Array<any>} value
 * @returns {Uint8Array}
 */
export function lcsProjectSrgbValue(value) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.lcsProjectSrgbValue(retptr, addBorrowedObject(value));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        var v1 = getArrayU8FromWasm0(r0, r1).slice();
        wasm.__wbindgen_export5(r0, r1 * 1, 1);
        return v1;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
        heap[stack_pointer++] = undefined;
    }
}

/**
 * @param {Array<any>} value
 * @returns {Float64Array | undefined}
 */
export function lcsToXyzValue(value) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.lcsToXyzValue(retptr, addBorrowedObject(value));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        var r3 = getDataViewMemory0().getInt32(retptr + 4 * 3, true);
        if (r3) {
            throw takeObject(r2);
        }
        let v1;
        if (r0 !== 0) {
            v1 = getArrayF64FromWasm0(r0, r1).slice();
            wasm.__wbindgen_export5(r0, r1 * 8, 8);
        }
        return v1;
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
        heap[stack_pointer++] = undefined;
    }
}

/**
 * Единственный публичный манифест численных возможностей.
 * @returns {NumericalCapabilityManifestV2}
 */
export function numericalCapabilityManifest() {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.numericalCapabilityManifest(retptr);
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        var r2 = getDataViewMemory0().getInt32(retptr + 4 * 2, true);
        if (r2) {
            throw takeObject(r1);
        }
        return takeObject(r0);
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

/**
 * Wire projection of one opaque/alpha proposal, packed as RGB24. Absence is kept distinct from black.
 * @param {Uint8Array} desired
 * @param {Uint8Array} backdrop
 * @param {number} alpha
 * @returns {number | undefined}
 */
export function rasterPaintProposal(desired, backdrop, alpha) {
    const ptr0 = passArray8ToWasm0(desired, wasm.__wbindgen_export);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passArray8ToWasm0(backdrop, wasm.__wbindgen_export);
    const len1 = WASM_VECTOR_LEN;
    const ret = wasm.rasterPaintProposal(ptr0, len0, ptr1, len1, alpha);
    return ret === Number.MAX_SAFE_INTEGER ? undefined : ret;
}
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg___wbindgen_bigint_get_as_i64_d968e41184ae354f: function(arg0, arg1) {
            const v = getObject(arg1);
            const ret = typeof(v) === 'bigint' ? v : undefined;
            getDataViewMemory0().setBigInt64(arg0 + 8 * 1, isLikeNone(ret) ? BigInt(0) : ret, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, !isLikeNone(ret), true);
        },
        __wbg___wbindgen_boolean_get_fa956cfa2d1bd751: function(arg0) {
            const v = getObject(arg0);
            const ret = typeof(v) === 'boolean' ? v : undefined;
            return isLikeNone(ret) ? 0xFFFFFF : ret ? 1 : 0;
        },
        __wbg___wbindgen_is_function_1ff95bcc5517c252: function(arg0) {
            const ret = typeof(getObject(arg0)) === 'function';
            return ret;
        },
        __wbg___wbindgen_is_null_ea9085d691f535d3: function(arg0) {
            const ret = getObject(arg0) === null;
            return ret;
        },
        __wbg___wbindgen_is_object_a27215656b807791: function(arg0) {
            const val = getObject(arg0);
            const ret = typeof(val) === 'object' && val !== null;
            return ret;
        },
        __wbg___wbindgen_is_undefined_c05833b95a3cf397: function(arg0) {
            const ret = getObject(arg0) === undefined;
            return ret;
        },
        __wbg___wbindgen_jsval_eq_e659fcf7b0e32763: function(arg0, arg1) {
            const ret = getObject(arg0) === getObject(arg1);
            return ret;
        },
        __wbg___wbindgen_memory_de265df8aadd6273: function() {
            const ret = wasm.memory;
            return addHeapObject(ret);
        },
        __wbg___wbindgen_module_a22faa8909381977: function() {
            const ret = wasmModule;
            return addHeapObject(ret);
        },
        __wbg___wbindgen_number_get_394265ed1e1b84ee: function(arg0, arg1) {
            const obj = getObject(arg1);
            const ret = typeof(obj) === 'number' ? obj : undefined;
            getDataViewMemory0().setFloat64(arg0 + 8 * 1, isLikeNone(ret) ? 0 : ret, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, !isLikeNone(ret), true);
        },
        __wbg___wbindgen_string_get_b0ca35b86a603356: function(arg0, arg1) {
            const obj = getObject(arg1);
            const ret = typeof(obj) === 'string' ? obj : undefined;
            var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_export, wasm.__wbindgen_export2);
            var len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_throw_344f42d3211c4765: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
        __wbg__wbg_cb_unref_fffb441def202758: function(arg0) {
            getObject(arg0)._wbg_cb_unref();
        },
        __wbg_bindingFailure_b966ec315ac9bab2: function(arg0, arg1, arg2) {
            const ret = bindingFailure(arg0 >>> 0, getStringFromWasm0(arg1, arg2));
            return addHeapObject(ret);
        },
        __wbg_buffer_0f212447ac64c53b: function(arg0) {
            const ret = getObject(arg0).buffer;
            return addHeapObject(ret);
        },
        __wbg_buffer_1238f2449a89002d: function(arg0) {
            const ret = getObject(arg0).buffer;
            return addHeapObject(ret);
        },
        __wbg_buffer_233df66b6f325d32: function(arg0) {
            const ret = getObject(arg0).buffer;
            return addHeapObject(ret);
        },
        __wbg_call_44b7209e1e252e6a: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
            const ret = getObject(arg0).call(getObject(arg1), getObject(arg2), getObject(arg3), getObject(arg4));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_call_a6e5c5dce5018821: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = getObject(arg0).call(getObject(arg1), getObject(arg2));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_call_e3b662382210db98: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = getObject(arg0).call(getObject(arg1), getObject(arg2), getObject(arg3));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_captureMaterialPorts_0d47238cef916080: function() { return handleError(function (arg0, arg1) {
            const ret = captureMaterialPorts(getObject(arg0), getObject(arg1));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_certificateError_5cd6249c6c2fdbca: function(arg0, arg1, arg2, arg3) {
            const ret = certificateError(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3));
            return addHeapObject(ret);
        },
        __wbg_certificateProjection_fd52cb8c16ec6870: function(arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13, arg14, arg15, arg16, arg17, arg18, arg19, arg20, arg21) {
            const ret = certificateProjection(arg0, getStringFromWasm0(arg1, arg2), getStringFromWasm0(arg3, arg4), arg5, getStringFromWasm0(arg6, arg7), getStringFromWasm0(arg8, arg9), getArrayU8FromWasm0(arg10, arg11), getStringFromWasm0(arg12, arg13), getStringFromWasm0(arg14, arg15), arg16, arg17 >>> 0, getArrayU8FromWasm0(arg18, arg19), getArrayU8FromWasm0(arg20, arg21));
            return addHeapObject(ret);
        },
        __wbg_copyOutputRgb_4bce192aeb9d9f65: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = copyOutputRgb(arg0, arg1, arg2);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_copyOutputTable_313555f6e3b9adad: function() { return handleError(function (arg0, arg1) {
            const ret = copyOutputTable(getArrayF64FromWasm0(arg0, arg1));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticColor_ec4eb9f047abaab8: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11) {
            const ret = diagnosticColor(getStringFromWasm0(arg0, arg1), arg2 >>> 0, arg3 >>> 0, getObject(arg4), arg5 === 0xFFFFFF ? undefined : arg5, arg6 === Number.MAX_SAFE_INTEGER ? undefined : arg6, arg7, arg8, arg9, arg10, arg11);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticConstraint_a780657fde5fb753: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8) {
            const ret = diagnosticConstraint(arg0 >>> 0, arg1 >>> 0, getObject(arg2), arg3 === 0xFFFFFF ? undefined : arg3, getObject(arg4), arg5 === 0 ? undefined : arg6, arg7 === 0 ? undefined : arg8);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticDomain_e7cbfe1a476e41a8: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = diagnosticDomain(arg0 >>> 0, arg1, arg2, arg3);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticFieldCase_6f460f4270383f85: function() { return handleError(function (arg0, arg1) {
            const ret = diagnosticFieldCase(arg0 >>> 0, arg1 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticSubject_9d98a6965b2b9470: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
            const ret = diagnosticSubject(getStringFromWasm0(arg0, arg1), arg2 >>> 0, arg3 >>> 0, arg4 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticTarget_5e6f2bb990154598: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = diagnosticTarget(arg0 >>> 0, arg1, arg2, arg3);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticTonalHierarchy_ba99c083d623986b: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13) {
            const ret = diagnosticTonalHierarchy(arg0 >>> 0, arg1 >>> 0, getObject(arg2), arg3 === 0xFFFFFF ? undefined : arg3, arg4 >>> 0, arg5 >>> 0, arg6, arg7, arg8, arg9, getStringFromWasm0(arg10, arg11), getStringFromWasm0(arg12, arg13));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticWitness_5e65bbfc0de00b6c: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = diagnosticWitness(getObject(arg0), getObject(arg1), getObject(arg2));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_diagnosticsProjection_8ea813851c35ba36: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = diagnosticsProjection(BigInt.asUintN(64, arg0), BigInt.asUintN(64, arg1), getObject(arg2), arg3 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_emptyDiagnosticCases_635ad369c39d2391: function() { return handleError(function (arg0) {
            const ret = emptyDiagnosticCases(arg0 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_for_e542e480b076809a: function(arg0, arg1) {
            const ret = Symbol.for(getStringFromWasm0(arg0, arg1));
            return addHeapObject(ret);
        },
        __wbg_get_507a50627bffa49b: function(arg0, arg1) {
            const ret = getObject(arg0)[arg1 >>> 0];
            return addHeapObject(ret);
        },
        __wbg_get_78f252d074a84d0b: function() { return handleError(function (arg0, arg1) {
            const ret = Reflect.get(getObject(arg0), getObject(arg1));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_get_index_173c6f28c33dc91e: function(arg0, arg1) {
            const ret = getObject(arg0)[arg1 >>> 0];
            return ret;
        },
        __wbg_get_index_5ce057e8bdc1a39b: function(arg0, arg1) {
            const ret = getObject(arg0)[arg1 >>> 0];
            return ret;
        },
        __wbg_get_index_f8ba33823e803372: function(arg0, arg1) {
            const ret = getObject(arg0)[arg1 >>> 0];
            return ret;
        },
        __wbg_instanceof_Float64Array_92032ec8f216bceb: function(arg0) {
            let result;
            try {
                result = getObject(arg0) instanceof Float64Array;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Int32Array_5000d537cf3f61f2: function(arg0) {
            let result;
            try {
                result = getObject(arg0) instanceof Int32Array;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_RangeError_7976f0547ad1279f: function(arg0) {
            let result;
            try {
                result = getObject(arg0) instanceof RangeError;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_instanceof_Uint32Array_27cc9a6a9eb3732e: function(arg0) {
            let result;
            try {
                result = getObject(arg0) instanceof Uint32Array;
            } catch (_) {
                result = false;
            }
            const ret = result;
            return ret;
        },
        __wbg_isArray_0677c962b281d01a: function(arg0) {
            const ret = Array.isArray(getObject(arg0));
            return ret;
        },
        __wbg_is_7b9d0b289033c7de: function(arg0, arg1) {
            const ret = Object.is(getObject(arg0), getObject(arg1));
            return ret;
        },
        __wbg_length_0133fa10e3234c57: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_length_1f0964f4a5e2c6d8: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_length_370319915dc99107: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_length_381d540857ec99e8: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_length_6c6d87ebecac88c0: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_length_a6f0e2586a65d524: function(arg0) {
            const ret = getObject(arg0).length;
            return ret;
        },
        __wbg_new_32b398fb48b6d94a: function() {
            const ret = new Array();
            return addHeapObject(ret);
        },
        __wbg_new_da52cf8fe3429cb2: function() {
            const ret = new Object();
            return addHeapObject(ret);
        },
        __wbg_new_from_slice_436218e44a4f55e4: function(arg0, arg1) {
            const ret = new Uint8ClampedArray(getArrayU8FromWasm0(arg0, arg1));
            return addHeapObject(ret);
        },
        __wbg_new_from_slice_7568ba55b4a7e81f: function(arg0, arg1) {
            const ret = new Uint32Array(getArrayU32FromWasm0(arg0, arg1));
            return addHeapObject(ret);
        },
        __wbg_new_from_slice_77cdfb7977362f3c: function(arg0, arg1) {
            const ret = new Uint8Array(getArrayU8FromWasm0(arg0, arg1));
            return addHeapObject(ret);
        },
        __wbg_new_from_slice_7e254b47c77fb8cc: function(arg0, arg1) {
            const ret = new Float64Array(getArrayF64FromWasm0(arg0, arg1));
            return addHeapObject(ret);
        },
        __wbg_new_typed_1824d93f294193e5: function(arg0, arg1) {
            try {
                var state0 = {a: arg0, b: arg1};
                var cb0 = (arg0, arg1) => {
                    const a = state0.a;
                    state0.a = 0;
                    try {
                        return __wasm_bindgen_func_elem_5302(a, state0.b, arg0, arg1);
                    } finally {
                        state0.a = a;
                    }
                };
                const ret = new Promise(cb0);
                return addHeapObject(ret);
            } finally {
                state0.a = 0;
            }
        },
        __wbg_parse_1c0d8a8656d7e016: function() { return handleError(function (arg0, arg1) {
            const ret = JSON.parse(getStringFromWasm0(arg0, arg1));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_programError_dd7ff842c1179e83: function(arg0, arg1, arg2, arg3, arg4, arg5) {
            const ret = programError(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3), getStringFromWasm0(arg4, arg5));
            return addHeapObject(ret);
        },
        __wbg_programFailure_bf2dcb6eb2a78780: function(arg0, arg1, arg2) {
            const ret = programFailure(arg0 >>> 0, getStringFromWasm0(arg1, arg2));
            return addHeapObject(ret);
        },
        __wbg_programruntime_new: function(arg0) {
            const ret = ProgramRuntime.__wrap(arg0);
            return addHeapObject(ret);
        },
        __wbg_programsnapshot_new: function(arg0) {
            const ret = ProgramSnapshot.__wrap(arg0);
            return addHeapObject(ret);
        },
        __wbg_prototypesetcall_0231ea8831998599: function(arg0, arg1, arg2) {
            Uint8ClampedArray.prototype.set.call(getArrayU8FromWasm0(arg0, arg1), getObject(arg2));
        },
        __wbg_prototypesetcall_18a0f7bcf4a5652d: function(arg0, arg1, arg2) {
            Int32Array.prototype.set.call(getArrayI32FromWasm0(arg0, arg1), getObject(arg2));
        },
        __wbg_prototypesetcall_21a175a0a8157491: function(arg0, arg1, arg2) {
            Float64Array.prototype.set.call(getArrayF64FromWasm0(arg0, arg1), getObject(arg2));
        },
        __wbg_prototypesetcall_4770620bbe4688a0: function(arg0, arg1, arg2) {
            Uint8Array.prototype.set.call(getArrayU8FromWasm0(arg0, arg1), getObject(arg2));
        },
        __wbg_prototypesetcall_62396032bc038599: function(arg0, arg1, arg2) {
            Uint32Array.prototype.set.call(getArrayU32FromWasm0(arg0, arg1), getObject(arg2));
        },
        __wbg_push_d2ae3af0c1217ae6: function(arg0, arg1) {
            const ret = getObject(arg0).push(getObject(arg1));
            return ret;
        },
        __wbg_queueMicrotask_0ab5b2d2393e99b9: function(arg0) {
            const ret = getObject(arg0).queueMicrotask;
            return addHeapObject(ret);
        },
        __wbg_queueMicrotask_6a09b7bc46549209: function(arg0) {
            queueMicrotask(getObject(arg0));
        },
        __wbg_rendererPixels_051f253c7cd8ac42: function() { return handleError(function (arg0, arg1) {
            const ret = rendererPixels(getObject(arg0), arg1 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportAccepted_b2737348beac2752: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4) {
            const ret = reportAccepted(getStringFromWasm0(arg0, arg1), arg2, arg3, arg4);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportArrayFreeze_d392a56001358e04: function() { return handleError(function (arg0) {
            const ret = reportArrayFreeze(getObject(arg0));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportArrayPush_43853b56786cb5ef: function() { return handleError(function (arg0, arg1) {
            reportArrayPush(getObject(arg0), getObject(arg1));
        }, arguments); },
        __wbg_reportArray_985e6ed161584010: function() { return handleError(function () {
            const ret = reportArray();
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportCell_63693095bd5ab3f9: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportCell(arg0 >>> 0, arg1 >>> 0, arg2 !== 0, getObject(arg3));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportCleanliness_afe3dbfa80163611: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10) {
            const ret = reportCleanliness(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3), getStringFromWasm0(arg4, arg5), getStringFromWasm0(arg6, arg7), arg8 >>> 0, arg9 >>> 0, arg10 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportContrastOrder_31a08455d1cfc3b1: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8) {
            const ret = reportContrastOrder(getStringFromWasm0(arg0, arg1), arg2, arg3, arg4, arg5, arg6, arg7, arg8 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportDomainAbsent_4d3507d38d039b4e: function() { return handleError(function () {
            const ret = reportDomainAbsent();
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportFieldWitness_89704b867bb223af: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5) {
            const ret = reportFieldWitness(arg0 === Number.MAX_SAFE_INTEGER ? undefined : arg0, arg1, arg2, arg3, arg4, arg5);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportField_7e8a71eeb4ea9d54: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13, arg14) {
            const ret = reportField(arg0 >>> 0, arg1 >>> 0, arg2 >>> 0, getArrayU8FromWasm0(arg3, arg4), getStringFromWasm0(arg5, arg6), getStringFromWasm0(arg7, arg8), getStringFromWasm0(arg9, arg10), arg11 >>> 0, getObject(arg12), takeObject(arg13), takeObject(arg14));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportGradientEvent_eb7a06691f95b5bb: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportGradientEvent(arg0 >>> 0, arg1 >>> 0, arg2, arg3);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportGradientRegion_30d44be6e16ac196: function() { return handleError(function (arg0, arg1) {
            const ret = reportGradientRegion(getObject(arg0), getObject(arg1));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportGradientStop_246f3377f621b40e: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportGradientStop(arg0, arg1, arg2, arg3);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportLightnessOrder_e736c9aaa25ee967: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11) {
            const ret = reportLightnessOrder(getStringFromWasm0(arg0, arg1), arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportPixelRegion_fd25d402db188de5: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportPixelRegion(arg0, arg1, arg2 >>> 0, arg3 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportPixel_10d05993f096193a: function() { return handleError(function (arg0, arg1) {
            const ret = reportPixel(arg0, arg1);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportProjection_0f985a24cdd1efa2: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9) {
            const ret = reportProjection(getArrayU8FromWasm0(arg0, arg1), arg2 >>> 0, BigInt.asUintN(64, arg3), getObject(arg4), getObject(arg5), getObject(arg6), getObject(arg7), getObject(arg8), getObject(arg9));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportReferenceCapacity_804135494bf94536: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = reportReferenceCapacity(arg0, arg1, arg2 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportReferenceCase_6d1dfef8c468a983: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8) {
            const ret = reportReferenceCase(arg0 >>> 0, getArrayU8FromWasm0(arg1, arg2), arg3, arg4, getStringFromWasm0(arg5, arg6), arg7, arg8);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportReferenceSelection_82e00a1c34a06d40: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6) {
            const ret = reportReferenceSelection(arg0 >>> 0, arg1 >>> 0, getStringFromWasm0(arg2, arg3), arg4 !== 0, getObject(arg5), getObject(arg6));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportRejected_080dc249dabe9cda: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6) {
            const ret = reportRejected(getStringFromWasm0(arg0, arg1), arg2, arg3, arg4, arg5, arg6);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportScenario_58f50ceb83bcf286: function() { return handleError(function (arg0, arg1) {
            const ret = reportScenario(arg0 >>> 0, arg1 >>> 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportSelectionComponent_6cb9397cd2d10051: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportSelectionComponent(getStringFromWasm0(arg0, arg1), getArrayU32FromWasm0(arg2, arg3));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportSeparation_83944a03178b4ada: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13) {
            const ret = reportSeparation(arg0 !== 0, getStringFromWasm0(arg1, arg2), arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12, arg13);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportSummary_b20db5ec5a98acf2: function() { return handleError(function (arg0, arg1, arg2, arg3) {
            const ret = reportSummary(getStringFromWasm0(arg0, arg1), getStringFromWasm0(arg2, arg3));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_reportTonalHierarchy_d66902023273594a: function() { return handleError(function (arg0, arg1, arg2, arg3, arg4, arg5, arg6, arg7, arg8, arg9, arg10, arg11, arg12) {
            const ret = reportTonalHierarchy(arg0 >>> 0, arg1 >>> 0, arg2 >>> 0, arg3 >>> 0, arg4, arg5, arg6, arg7, getStringFromWasm0(arg8, arg9), getStringFromWasm0(arg10, arg11), arg12 !== 0);
            return addHeapObject(ret);
        }, arguments); },
        __wbg_resolve_2191a4dfe481c25b: function(arg0) {
            const ret = Promise.resolve(getObject(arg0));
            return addHeapObject(ret);
        },
        __wbg_set_8535240470bf2500: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Reflect.set(getObject(arg0), getObject(arg1), getObject(arg2));
            return ret;
        }, arguments); },
        __wbg_slice_98cd7bf3da2f2620: function(arg0, arg1, arg2) {
            const ret = getObject(arg0).slice(arg1 >>> 0, arg2 >>> 0);
            return addHeapObject(ret);
        },
        __wbg_snapshotRendererPixels_057d1eb6c798bd8d: function() { return handleError(function (arg0) {
            const ret = snapshotRendererPixels(getObject(arg0));
            return addHeapObject(ret);
        }, arguments); },
        __wbg_static_accessor_GLOBAL_4ef717fb391d88b7: function() {
            const ret = typeof global === 'undefined' ? null : global;
            return isLikeNone(ret) ? 0 : addHeapObject(ret);
        },
        __wbg_static_accessor_GLOBAL_THIS_8d1badc68b5a74f4: function() {
            const ret = typeof globalThis === 'undefined' ? null : globalThis;
            return isLikeNone(ret) ? 0 : addHeapObject(ret);
        },
        __wbg_static_accessor_SELF_146583524fe1469b: function() {
            const ret = typeof self === 'undefined' ? null : self;
            return isLikeNone(ret) ? 0 : addHeapObject(ret);
        },
        __wbg_static_accessor_WINDOW_f2829a2234d7819e: function() {
            const ret = typeof window === 'undefined' ? null : window;
            return isLikeNone(ret) ? 0 : addHeapObject(ret);
        },
        __wbg_subarray_3ed232c8a6baee09: function(arg0, arg1, arg2) {
            const ret = getObject(arg0).subarray(arg1 >>> 0, arg2 >>> 0);
            return addHeapObject(ret);
        },
        __wbg_then_16d107c451e9905d: function(arg0, arg1, arg2) {
            const ret = getObject(arg0).then(getObject(arg1), getObject(arg2));
            return addHeapObject(ret);
        },
        __wbg_then_6ec10ae38b3e92f7: function(arg0, arg1) {
            const ret = getObject(arg0).then(getObject(arg1));
            return addHeapObject(ret);
        },
        __wbindgen_cast_0000000000000001: function(arg0, arg1) {
            // Cast intrinsic for `Closure(Closure { owned: true, function: Function { arguments: [Externref], shim_idx: 221, ret: Result(Unit), inner_ret: Some(Result(Unit)) }, mutable: true }) -> Externref`.
            const ret = makeMutClosure(arg0, arg1, __wasm_bindgen_func_elem_5300);
            return addHeapObject(ret);
        },
        __wbindgen_cast_0000000000000002: function(arg0) {
            // Cast intrinsic for `F64 -> Externref`.
            const ret = arg0;
            return addHeapObject(ret);
        },
        __wbindgen_cast_0000000000000003: function(arg0, arg1) {
            // Cast intrinsic for `Ref(String) -> Externref`.
            const ret = getStringFromWasm0(arg0, arg1);
            return addHeapObject(ret);
        },
        __wbindgen_cast_0000000000000004: function(arg0) {
            // Cast intrinsic for `U64 -> Externref`.
            const ret = BigInt.asUintN(64, arg0);
            return addHeapObject(ret);
        },
        __wbindgen_object_clone_ref: function(arg0) {
            const ret = getObject(arg0);
            return addHeapObject(ret);
        },
        __wbindgen_object_drop_ref: function(arg0) {
            takeObject(arg0);
        },
    };
    return {
        __proto__: null,
        "./labcolors_bg.js": import0,
    };
}

function __wasm_bindgen_func_elem_5300(arg0, arg1, arg2) {
    try {
        const retptr = wasm.__wbindgen_add_to_stack_pointer(-16);
        wasm.__wasm_bindgen_func_elem_5300(retptr, arg0, arg1, addHeapObject(arg2));
        var r0 = getDataViewMemory0().getInt32(retptr + 4 * 0, true);
        var r1 = getDataViewMemory0().getInt32(retptr + 4 * 1, true);
        if (r1) {
            throw takeObject(r0);
        }
    } finally {
        wasm.__wbindgen_add_to_stack_pointer(16);
    }
}

function __wasm_bindgen_func_elem_5302(arg0, arg1, arg2, arg3) {
    wasm.__wasm_bindgen_func_elem_5302(arg0, arg1, addHeapObject(arg2), addHeapObject(arg3));
}

const AttachedMaterializationAuthorityFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_attachedmaterializationauthority_free(ptr, 1));
const ColorPixelAreaFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_colorpixelarea_free(ptr, 1));
const ColorPixelAxisFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_colorpixelaxis_free(ptr, 1));
const ColorPixelCoverageFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_colorpixelcoverage_free(ptr, 1));
const ColorPixelGridFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_colorpixelgrid_free(ptr, 1));
const ColorPixelPlaneFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_colorpixelplane_free(ptr, 1));
const ProgramAttachedRenderFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_programattachedrender_free(ptr, 1));
const ProgramAttachedSnapshotFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_programattachedsnapshot_free(ptr, 1));
const ProgramAttachmentFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_programattachment_free(ptr, 1));
const ProgramRuntimeFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_programruntime_free(ptr, 1));
const ProgramSnapshotFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_programsnapshot_free(ptr, 1));
const RasterChoiceFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_rasterchoice_free(ptr, 1));
const RasterReferenceFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_rasterreference_free(ptr, 1));
const RegisteredPixelInputsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_registeredpixelinputs_free(ptr, 1));

function addHeapObject(obj) {
    if (heap_next === heap.length) heap.push(heap.length + 1);
    const idx = heap_next;
    heap_next = heap[idx];

    heap[idx] = obj;
    return idx;
}

function _assertClass(instance, klass) {
    if (!(instance instanceof klass)) {
        throw new Error(`expected instance of ${klass.name}`);
    }
}

function addBorrowedObject(obj) {
    if (stack_pointer == 1) throw new Error('out of js stack');
    heap[--stack_pointer] = obj;
    return stack_pointer;
}

const CLOSURE_DTORS = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(state => wasm.__wbindgen_export4(state.a, state.b));

function dropObject(idx) {
    if (idx < 1028) return;
    heap[idx] = heap_next;
    heap_next = idx;
}

function getArrayF64FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getFloat64ArrayMemory0().subarray(ptr / 8, ptr / 8 + len);
}

function getArrayI32FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getInt32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
}

function getArrayU32FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
}

function getArrayU8FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
}

let cachedDataViewMemory0 = null;
function getDataViewMemory0() {
    if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
        cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
    }
    return cachedDataViewMemory0;
}

let cachedFloat64ArrayMemory0 = null;
function getFloat64ArrayMemory0() {
    if (cachedFloat64ArrayMemory0 === null || cachedFloat64ArrayMemory0.byteLength === 0) {
        cachedFloat64ArrayMemory0 = new Float64Array(wasm.memory.buffer);
    }
    return cachedFloat64ArrayMemory0;
}

let cachedInt32ArrayMemory0 = null;
function getInt32ArrayMemory0() {
    if (cachedInt32ArrayMemory0 === null || cachedInt32ArrayMemory0.byteLength === 0) {
        cachedInt32ArrayMemory0 = new Int32Array(wasm.memory.buffer);
    }
    return cachedInt32ArrayMemory0;
}

function getStringFromWasm0(ptr, len) {
    return decodeText(ptr >>> 0, len);
}

let cachedUint32ArrayMemory0 = null;
function getUint32ArrayMemory0() {
    if (cachedUint32ArrayMemory0 === null || cachedUint32ArrayMemory0.byteLength === 0) {
        cachedUint32ArrayMemory0 = new Uint32Array(wasm.memory.buffer);
    }
    return cachedUint32ArrayMemory0;
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function getObject(idx) { return heap[idx]; }

function handleError(f, args) {
    try {
        return f.apply(this, args);
    } catch (e) {
        wasm.__wbindgen_export3(addHeapObject(e));
    }
}

let heap = new Array(1024).fill(undefined);
heap.push(undefined, null, true, false);

let heap_next = heap.length;

function isLikeNone(x) {
    return x === undefined || x === null;
}

function makeMutClosure(arg0, arg1, f) {
    const state = { a: arg0, b: arg1, cnt: 1 };
    const real = (...args) => {

        // First up with a closure we increment the internal reference
        // count. This ensures that the Rust closure environment won't
        // be deallocated while we're invoking it.
        state.cnt++;
        const a = state.a;
        state.a = 0;
        try {
            return f(a, state.b, ...args);
        } finally {
            state.a = a;
            real._wbg_cb_unref();
        }
    };
    real._wbg_cb_unref = () => {
        if (--state.cnt === 0) {
            wasm.__wbindgen_export4(state.a, state.b);
            state.a = 0;
            CLOSURE_DTORS.unregister(state);
        }
    };
    CLOSURE_DTORS.register(real, state, state);
    return real;
}

function passArray32ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 4, 4) >>> 0;
    getUint32ArrayMemory0().set(arg, ptr / 4);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArrayF64ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 8, 8) >>> 0;
    getFloat64ArrayMemory0().set(arg, ptr / 8);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passStringToWasm0(arg, malloc, realloc) {
    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }
    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = cachedTextEncoder.encodeInto(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}

let stack_pointer = 1024;

function takeObject(idx) {
    const ret = getObject(idx);
    dropObject(idx);
    return ret;
}

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
cachedTextDecoder.decode();
const MAX_SAFARI_DECODE_BYTES = 2146435072;
let numBytesDecoded = 0;
function decodeText(ptr, len) {
    numBytesDecoded += len;
    if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
        cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
        cachedTextDecoder.decode();
        numBytesDecoded = len;
    }
    return cachedTextDecoder.decode(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

const cachedTextEncoder = new TextEncoder();

if (!('encodeInto' in cachedTextEncoder)) {
    cachedTextEncoder.encodeInto = function (arg, view) {
        const buf = cachedTextEncoder.encode(arg);
        view.set(buf);
        return {
            read: arg.length,
            written: buf.length
        };
    };
}

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
function __wbg_finalize_init(instance, module) {
    wasmInstance = instance;
    wasm = instance.exports;
    wasmModule = module;
    cachedDataViewMemory0 = null;
    cachedFloat64ArrayMemory0 = null;
    cachedInt32ArrayMemory0 = null;
    cachedUint32ArrayMemory0 = null;
    cachedUint8ArrayMemory0 = null;
    return wasm;
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);
            } catch (e) {
                const validResponse = module.ok && expectedResponseType(module.type);

                if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else { throw e; }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);
    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };
        } else {
            return instance;
        }
    }

    function expectedResponseType(type) {
        switch (type) {
            case 'basic': case 'cors': case 'default': return true;
        }
        return false;
    }
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (module !== undefined) {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();
    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }
    const instance = new WebAssembly.Instance(module, imports);
    return __wbg_finalize_init(instance, module);
}

async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;


    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (module_or_path === undefined) {
        module_or_path = new URL('labcolors_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
